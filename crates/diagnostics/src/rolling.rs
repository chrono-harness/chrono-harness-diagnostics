//! Bounded, process-safe JSONL files. Only the explicitly selected log family is touched.
#[cfg(not(verus_keep_ghost))]
use crate::verus;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

verus! {
pub fn generation_deadline(born: u64, seconds: u64) -> (deadline: Option<u64>)
    ensures
        if seconds == 0 || born as int + seconds as int > u64::MAX {
            deadline.is_none()
        } else {
            deadline == Some((born + seconds) as u64)
        },
{
    if seconds == 0 || seconds > u64::MAX - born {
        None
    } else {
        Some(born + seconds)
    }
}

pub fn generation_expired(deadline: u64, observed: u64) -> (expired: bool)
    ensures expired == (observed >= deadline),
{
    observed >= deadline
}

pub const MAX_RUNTIME_LOG_BYTES: u64 = 64 * 1024 * 1024;

/// Rewinding and reading the opened file are only necessary after both gates.
pub fn legacy_expiry<E, F>(deadline: u64, observed: u64, length: u64, inspect: F)
    -> (out: Result<bool, E>)
    where F: FnOnce() -> Result<bool, E>,
    requires inspect.requires(()),
    ensures if observed < deadline || length == 0 || length > MAX_RUNTIME_LOG_BYTES {
        out == Ok::<bool, E>(false)
    } else { inspect.ensures((), out) },
{
    if !generation_expired(deadline, observed) || length == 0 || length > MAX_RUNTIME_LOG_BYTES {
        Ok(false)
    } else { inspect() }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LegacyRead { End(u64), Invalid, Record(usize) }

/// read_until fills the cleared buffer. The Take limit is relevant only at EOF:
/// a buffered reader can already have fetched bytes belonging to later rows.
pub fn legacy_row<D, L>(row: &[u8], decode: D, limit: L) -> (out: LegacyRead)
    where D: FnOnce(&[u8]) -> bool, L: FnOnce() -> u64,
    requires decode.requires((row,)), limit.requires(()),
    ensures if row.len() == 0 {
        exists|left: u64| #[trigger] limit.ensures((), left) && out == LegacyRead::End(left)
    } else if row[row.len() - 1] != 10u8 {
        out == LegacyRead::Invalid
    } else {
        exists|valid: bool| #[trigger] decode.ensures((row,), valid)
            && out == if valid { LegacyRead::Record(row.len() as usize) } else { LegacyRead::Invalid }
    },
{
    if row.len() == 0 { LegacyRead::End(limit()) }
    else if row[row.len() - 1] != 10u8 || !decode(row) { LegacyRead::Invalid }
    else { LegacyRead::Record(row.len()) }
}

/// Each recursive step witnesses one actual read. Only a complete record
/// consumes bytes; the first rejection, EOF or I/O error ends the trace.
#[verifier::prophetic]
pub open spec fn legacy_result<S, E, F: Fn(S) -> (S, Result<LegacyRead, E>)>(
    state: S, left: u64, read: F, out: Result<bool, E>,
) -> bool
    decreases left,
{
    exists|step: (S, Result<LegacyRead, E>)| #[trigger] read.ensures((state,), step)
        && match step.1 {
            Err(e) => out == Err::<bool, E>(e),
            Ok(LegacyRead::End(limit)) => out == Ok::<bool, E>(left == 0 && limit == 0),
            Ok(LegacyRead::Invalid) => out == Ok::<bool, E>(false),
            Ok(LegacyRead::Record(n)) => if 0 < n <= left {
                legacy_result(step.0, (left - n) as u64, read, out)
            } else { out == Ok::<bool, E>(false) },
        }
}

pub fn scan_legacy_rows<S, E, F>(initial: S, length: u64, read: F) -> (out: Result<bool, E>)
    where F: Fn(S) -> (S, Result<LegacyRead, E>),
    requires forall|s: S| read.requires((s,)),
    ensures legacy_result(initial, length, read, out),
{
    let mut state = initial;
    let mut left = length;
    loop
        invariant
            forall|s: S| read.requires((s,)),
            forall|out: Result<bool, E>| #[trigger] legacy_result(state, left, read, out)
                ==> legacy_result(initial, length, read, out),
        decreases left,
    {
        let ghost before = state;
        let step = read(state);
        let ghost witness = step;
        let (next, row) = step;
        let terminal = match row {
            Err(e) => Err(e),
            Ok(LegacyRead::End(limit)) => Ok(left == 0 && limit == 0),
            Ok(LegacyRead::Record(n)) if n > 0 && n as u64 <= left => {
                let after = left - n as u64;
                assert forall|out: Result<bool, E>| #[trigger] legacy_result(next, after, read, out)
                    implies legacy_result(before, left, read, out) by {
                    assert(read.ensures((before,), witness));
                }
                left = after;
                state = next;
                continue;
            },
            _ => Ok(false),
        };
        assert(legacy_result(before, left, read, terminal));
        return terminal;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ExpirationIdentity { Same, Changed, Replaced }

/// The standard library observes each timestamp. An error on the current path
/// precedes reading the open file; either error reaches the caller unchanged.
pub fn matching_modified<T, E, O, Q>(current: Result<T, E>, opened: O, equal: Q)
    -> (out: Result<bool, E>)
    where O: FnOnce() -> Result<T, E>, Q: FnOnce(T, T) -> bool,
    requires opened.requires(()), forall|a: T, b: T| equal.requires((a, b)),
    ensures match current {
        Err(e) => out == Err::<bool, E>(e),
        Ok(a) => match out {
            Err(e) => opened.ensures((), Err::<T, E>(e)),
            Ok(same) => exists|b: T| opened.ensures((), Ok::<T, E>(b))
                && equal.ensures((a, b), same),
        },
    },
{
    match current {
        Err(e) => Err(e),
        Ok(a) => match opened() { Err(e) => Err(e), Ok(b) => Ok(equal(a, b)) },
    }
}

pub fn matching_birth<T, Q>(current: Option<T>, opened: Option<T>, equal: Q) -> (same: bool)
    where Q: FnOnce(T, T) -> bool,
    requires forall|a: T, b: T| equal.requires((a, b)),
    ensures match (current, opened) {
        (Some(a), Some(b)) => equal.ensures((a, b), same),
        (None, None) => same,
        _ => !same,
    },
{
    match (current, opened) {
        (Some(a), Some(b)) => equal(a, b),
        (None, None) => true,
        _ => false,
    }
}

pub fn matching_node<I>(current_dev: u64, opened_dev: u64, inodes: I) -> (same: bool)
    where I: FnOnce() -> (u64, u64),
    requires inodes.requires(()),
    ensures if current_dev != opened_dev { !same } else {
        exists|pair: (u64, u64)| #[trigger] inodes.ensures((), pair) && same == (pair.0 == pair.1)
    },
{
    if current_dev != opened_dev { return false; }
    let pair = inodes();
    pair.0 == pair.1
}

/// Observations are lazy: a comparison after the first mismatch or error is
/// never needed. File type, lengths and timestamps share the "changed" reason.
pub fn expiration_identity<E, L, M, B, N>(
    regular: bool, lengths: L, modified: M, birth: B, node: N,
) -> (out: Result<ExpirationIdentity, E>)
    where L: FnOnce() -> (u64, u64), M: FnOnce() -> Result<bool, E>,
          B: FnOnce() -> bool, N: FnOnce() -> bool,
    requires lengths.requires(()), modified.requires(()), birth.requires(()), node.requires(()),
    ensures if !regular { out == Ok::<_, E>(ExpirationIdentity::Changed) } else {
        exists|pair: (u64, u64)| #[trigger] lengths.ensures((), pair)
            && if pair.0 != pair.1 { out == Ok::<_, E>(ExpirationIdentity::Changed) }
               else { match out {
                   Err(e) => modified.ensures((), Err::<bool, E>(e)),
                   Ok(ExpirationIdentity::Changed) => modified.ensures((), Ok::<bool, E>(false))
                       || (modified.ensures((), Ok::<bool, E>(true)) && birth.ensures((), false)),
                   Ok(ExpirationIdentity::Replaced) => modified.ensures((), Ok::<bool, E>(true))
                       && birth.ensures((), true) && node.ensures((), false),
                   Ok(ExpirationIdentity::Same) => modified.ensures((), Ok::<bool, E>(true))
                       && birth.ensures((), true) && node.ensures((), true),
               } }
    },
{
    if !regular { return Ok(ExpirationIdentity::Changed); }
    let pair = lengths();
    if pair.0 != pair.1 { return Ok(ExpirationIdentity::Changed); }
    match modified() {
        Err(e) => Err(e),
        Ok(false) => Ok(ExpirationIdentity::Changed),
        Ok(true) => {
            if !birth() { Ok(ExpirationIdentity::Changed) }
            else if !node() { Ok(ExpirationIdentity::Replaced) }
            else { Ok(ExpirationIdentity::Same) }
        },
    }
}

/// Only an unchanged expired entry may reach the unlink operation.
pub fn remove_expired<E, I, C, R, D>(
    expired: bool, identify: I, changed: C, replaced: R, unlink: D,
) -> (out: Result<bool, E>)
    where I: FnOnce() -> Result<ExpirationIdentity, E>, C: FnOnce() -> E,
          R: FnOnce() -> E, D: FnOnce() -> Result<(), E>,
    requires identify.requires(()), changed.requires(()), replaced.requires(()), unlink.requires(()),
    ensures if !expired { out == Ok::<bool, E>(false) } else {
        match out {
            Ok(removed) => removed
                && identify.ensures((), Ok::<_, E>(ExpirationIdentity::Same))
                && unlink.ensures((), Ok::<(), E>(())),
            Err(e) => identify.ensures((), Err::<ExpirationIdentity, E>(e))
                || (identify.ensures((), Ok::<_, E>(ExpirationIdentity::Changed))
                    && changed.ensures((), e))
                || (identify.ensures((), Ok::<_, E>(ExpirationIdentity::Replaced))
                    && replaced.ensures((), e))
                || (identify.ensures((), Ok::<_, E>(ExpirationIdentity::Same))
                    && unlink.ensures((), Err::<(), E>(e))),
        }
    },
{
    if !expired { return Ok(false); }
    match identify()? {
        ExpirationIdentity::Changed => Err(changed()),
        ExpirationIdentity::Replaced => Err(replaced()),
        ExpirationIdentity::Same => {
            unlink()?;
            Ok(true)
        },
    }
}

pub fn remove_staged<E, U, D>(
    staged: &[u8], canonical: &[u8], unknown: U, unlink: D,
) -> (out: Result<(), E>)
    where U: FnOnce() -> E, D: FnOnce() -> Result<(), E>,
    requires unknown.requires(()), unlink.requires(()),
    ensures if staged.len() <= canonical.len()
        && forall|i: int| 0 <= i < staged.len() ==> staged[i] == canonical[i] {
        unlink.ensures((), out)
    } else { out.is_err() && unknown.ensures((), out->Err_0) },
{
    if !staged_header_matches(staged, canonical) {
        return Err(unknown());
    }
    unlink()
}

/// Before the first deadline digit, every writer header has the same prefix.
pub fn staged_deadline(decoded: Option<u64>) -> (deadline: u64)
    ensures deadline > 0,
        match decoded { Some(n) if n > 0 => deadline == n, _ => deadline == 1 },
{
    match decoded { Some(n) if n > 0 => n, _ => 1 }
}

/// The witness is serialized by the writer itself. Even a decoder that
/// accepts trailing bytes cannot authorize deleting those bytes.
pub fn staged_header_matches(staged: &[u8], writer_header: &[u8]) -> (matches: bool)
    ensures matches == (staged.len() <= writer_header.len()
        && forall|i: int| 0 <= i < staged.len() ==> staged[i] == writer_header[i]),
{
    if staged.len() > writer_header.len() { return false; }
    let mut i = 0usize;
    while i < staged.len()
        invariant i <= staged.len() <= writer_header.len(),
            forall|j: int| 0 <= j < i ==> staged[j] == writer_header[j],
        decreases staged.len() - i,
    {
        if staged[i] != writer_header[i] { return false; }
        i += 1;
    }
    true
}

}
#[cfg(not(verus_keep_ghost))]
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(not(verus_keep_ghost))]
use serde::{Deserialize, Serialize};

#[cfg(not(verus_keep_ghost))]
pub use crate::verified_rolling::MAX_FILES;

#[cfg(not(verus_keep_ghost))]
const GENERATION_SCHEMA: &str = "chrono-runtime-log-generation/v1";
#[cfg(not(verus_keep_ghost))]
const GENERATION_PREFIX: &[u8] = b"{\"schema\":\"chrono-runtime-log-generation/v1\"";
#[cfg(not(verus_keep_ghost))]
const HEADER_LIMIT: u64 = 128;

#[cfg(not(verus_keep_ghost))]
pub struct RollingFile {
    directory: PathBuf,
    max_bytes: u64,
    max_files: usize,
    keep_seconds: Option<u64>,
}

#[cfg(not(verus_keep_ghost))]
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Generation {
    schema: String,
    deadline: u64,
}

#[cfg(not(verus_keep_ghost))]
pub use crate::verified_runtime::ExpiredLogs;

#[cfg(not(verus_keep_ghost))]
// verus-boundary 767a023796a91c43fc6838b830696a92378c608047731cd4f0b93bc13207c355 Constructs an InvalidInput io::Error carrying the caller's message.
fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(not(verus_keep_ghost))]
// verus-boundary e6f89ee414c4b86047ec1caeec1657c11738678f3a99565fa3167d2519ca8410 Reads the OS clock and propagates SystemTimeError on a pre-epoch observation.
pub(crate) fn unix_seconds() -> io::Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|age| age.as_secs())
        .map_err(io::Error::other)
}

#[cfg(not(verus_keep_ghost))]
// verus-boundary d5102311a6e0f2fb912e5993801aad7d209f5fc723e5bbb7b90495a1453b6b29 Passes symlink metadata and native NotFound observations into regular_member.
fn regular(path: &Path) -> io::Result<bool> {
    crate::verified_rolling::regular_member(
        fs::symlink_metadata(path).map(|metadata| metadata.is_file()),
        |error: &io::Error| error.kind() == io::ErrorKind::NotFound,
        || {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "log member must be a regular file",
            )
        },
    )
}

#[cfg(not(verus_keep_ghost))]
impl RollingFile {
    /// `directory` is exclusively adopted for this program-owned log family.
    /// `max_files` includes the current file. Existing excess members are retired on open.
    // verus-boundary 54b8d16ee989b42cc2f7acd832884f2f49d5c31d1dd717753e1d7f8e46727344 Opens the caller's adopted path without an age window via open_with_window.
    pub fn open(directory: &Path, max_bytes: u64, max_files: usize) -> io::Result<Self> {
        Self::open_with_window(directory, max_bytes, max_files, None)
    }

    // verus-boundary a1d777fb62216b749685b8305a9fdfb2bd9bbb651d78adab170bd995c58709b6 Applies valid_bounds and retention_window_valid to directory creation and supplies locked filesystem calls to adopt_members.
    pub(crate) fn open_with_window(
        directory: &Path,
        max_bytes: u64,
        max_files: usize,
        keep_seconds: Option<u64>,
    ) -> io::Result<Self> {
        if !crate::verified_rolling::valid_bounds(max_bytes, max_files) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "log bounds must be positive; max_files must be at most 64",
            ));
        }
        if !crate::runtime::retention_window_valid(keep_seconds) {
            return Err(invalid("log retention must be positive"));
        }
        Self::check_directory(directory, true)?;
        let writer = Self {
            directory: directory.to_owned(),
            max_bytes,
            max_files,
            keep_seconds,
        };
        let _lock = writer.lock()?;
        // Validate all reserved slots before deleting any, including a changed policy's excess.
        crate::verified_rolling::adopt_members(
            (),
            max_files,
            |(), index| ((), regular(&writer.path(index))),
            |(), index| ((), fs::remove_file(writer.path(index))),
        )
        .1?;
        Ok(writer)
    }

    // Walk explicit components only; never follow a directory alias during disposal.
    // verus-boundary 4d34b4e314d3701493d429195fca77b762d105b34b803d3673e0a615ab267a77 Walks native path components and supplies creation and metadata observations to visit_directory and finish_directory_create.
    fn check_directory(directory: &Path, create: bool) -> io::Result<bool> {
        use crate::verified_rolling::{finish_directory_create, regular_member, visit_directory};

        let mut checked = PathBuf::new();
        for component in directory.components() {
            checked.push(component);
            let present = regular_member(
                fs::symlink_metadata(&checked).map(|metadata| metadata.is_dir()),
                |error: &io::Error| error.kind() == io::ErrorKind::NotFound,
                || invalid("log directory contains an alias or non-directory"),
            );
            if !visit_directory(present, create, || {
                finish_directory_create(
                    fs::create_dir(&checked),
                    |error: &io::Error| error.kind() == io::ErrorKind::AlreadyExists,
                    || fs::symlink_metadata(&checked).map(|metadata| metadata.is_dir()),
                )
            })? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    // verus-boundary e0653fb67b17014618d2cde62bc77365dd0370a6c9d9cd79d532c240036d1925 Resolves a slot relative to the writer's adopted directory.
    fn path(&self, index: usize) -> PathBuf {
        Self::member(&self.directory, index)
    }

    // verus-boundary eca603bdf75e32c05f839acb3aa5804b637bcf99cc3da292e11e790bbbbfcb7f Encodes the active or numbered JSONL member name in a native PathBuf.
    fn member(directory: &Path, index: usize) -> PathBuf {
        directory.join(if index == 0 {
            "runtime.jsonl".into()
        } else {
            format!("runtime.{index}.jsonl")
        })
    }

    // verus-boundary b4bbfc72eb49746961642f602390016883b5bd7e549aba3fcdb76520be319b2e Opens a separate OS file description and acquires the family lock.
    fn lock(&self) -> io::Result<File> {
        let path = self.directory.join("runtime.lock");
        regular(&path)?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)?;
        // A separate open description per write prevents one thread from releasing another's lock.
        // File::lock blocks in the OS and is released by close, including process termination.
        file.lock()?;
        Ok(file)
    }

    // verus-boundary 570c92f205e660e3df043c01be8919168e4a5c03d830e3d637fff550c0a8b537 Supplies symlink metadata, remove and rename calls to rotate_members while holding the family lock.
    fn rotate(&self) -> io::Result<()> {
        crate::verified_rolling::rotate_members(
            (),
            self.max_files,
            |(), index| ((), regular(&self.path(index))),
            |(), index| ((), fs::remove_file(self.path(index))),
            |(), source, target| ((), fs::rename(self.path(source), self.path(target))),
        )
        .1
    }

    // verus-boundary ef04f865a2472d6640a6ce5a5f14e53159e16a0b2a706900d8bf7395e1a13b28 Reads a bounded header and applies generation_header_kind before Serde decoding.
    fn generation(file: &File) -> io::Result<Option<Generation>> {
        use crate::verified_rolling::{HeaderKind, generation_header_kind};

        let mut header = Vec::new();
        BufReader::new(file)
            .take(HEADER_LIMIT)
            .read_until(b'\n', &mut header)?;
        // A former v1 log opens directly with a chrono-log/v1 record.
        match generation_header_kind(&header, GENERATION_PREFIX) {
            HeaderKind::Legacy => Ok(None),
            HeaderKind::Incomplete => Err(invalid("incomplete log generation header")),
            HeaderKind::Decode => serde_json::from_slice(&header)
                .map(Some)
                .map_err(io::Error::other),
        }
    }

    // verus-boundary 1c03fd495efb56965656ff356f2465a84b479861238b90d976240f7ea1c813ba Reads staged bytes, serializes the canonical writer header and supplies the unlink callback to remove_staged.
    fn clear_pending(directory: &Path) -> io::Result<()> {
        let path = directory.join("runtime.pending");
        if regular(&path)? {
            let mut bytes = Vec::new();
            File::open(&path)?
                .take(HEADER_LIMIT + 1)
                .read_to_end(&mut bytes)?;
            // Closing the JSON object lets Serde recover a deadline even if
            // the write stopped inside its digits. Compare the original bytes.
            let mut decoder =
                serde_json::Deserializer::from_reader(bytes.as_slice().chain(&b"}"[..]));
            let decoded = Generation::deserialize(&mut decoder)
                .ok()
                .map(|g| g.deadline);
            let canonical = Self::generation_header(staged_deadline(decoded))?;
            remove_staged(
                &bytes,
                &canonical,
                || invalid("unknown file at the log generation staging path"),
                || fs::remove_file(&path),
            )?;
        }
        Ok(())
    }

    // verus-boundary 9921fb453d365b1124b35f655b29f6b820b0dbc84cc808810bbac69e46e3ce45 Serializes the generation schema and deadline as a newline-terminated JSON record.
    fn generation_header(deadline: u64) -> io::Result<Vec<u8>> {
        let generation = Generation {
            schema: GENERATION_SCHEMA.into(),
            deadline,
        };
        let mut header = serde_json::to_vec(&generation).map_err(io::Error::other)?;
        header.push(b'\n');
        Ok(header)
    }

    // verus-boundary e87f911bc48b185a3e76e8e3deb2765a99236acfba4e5ed1847269a47275e445 Supplies locked generation metadata and the write, sync, rename and append operations to publish_generation.
    fn write_expiring(&self, bytes: &[u8], keep: u64) -> io::Result<usize> {
        let now = unix_seconds()?;
        let deadline = generation_deadline(now, keep)
            .ok_or_else(|| invalid("log deadline exceeds supported time range"))?;
        let header = Self::generation_header(deadline)?;
        if !crate::verified_rolling::generation_record_fits(
            bytes.len() as u64,
            header.len() as u64,
            self.max_bytes,
        ) {
            return Err(invalid("log record and generation header exceed max_bytes"));
        }
        Self::clear_pending(&self.directory)?;
        let path = self.path(0);
        if regular(&path)? {
            let file = OpenOptions::new().read(true).append(true).open(&path)?;
            use crate::verified_rolling::writing::{GenerationAction, generation_action};
            match generation_action(
                Self::generation(&file)?.map(|generation| generation.deadline),
                now,
                self.max_bytes,
                bytes.len() as u64,
                || file.metadata().map(|metadata| metadata.len()),
            )? {
                GenerationAction::Remove => fs::remove_file(&path)?,
                GenerationAction::Rotate => self.rotate()?,
                GenerationAction::Append => {
                    return Self::append_record(file, bytes);
                }
            }
        }
        // This exact staging name holds only the generation header. A failed
        // or interrupted first write leaves no unreported business row there.
        let pending = self.directory.join("runtime.pending");
        crate::verified_rolling::writing::publish_generation(
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&pending),
            |mut file| {
                file.write_all(&header)?;
                Ok(file)
            },
            File::sync_all,
            || fs::rename(pending, path),
            |file| Self::append_record(file, bytes),
        )
    }

    // verus-boundary cf0da660d782f31bd8a8e96fe4e17a19faa64e5023a10f77abeb7eafa3f132f0 Supplies File write_all and flush on the locked writer's handle to writing::append_record.
    fn append_record(file: File, bytes: &[u8]) -> io::Result<usize> {
        crate::verified_rolling::writing::append_record(
            file,
            bytes.len(),
            |mut file| {
                file.write_all(bytes)?;
                Ok(file)
            },
            |mut file| file.flush(),
        )
    }

    // verus-boundary 0f9a3d4025ea4fa4c26070ece43a08261bde52be171687905a5e56c387817941 Supplies the family lock, pending result and per-path file operations to with_expiry_lock and sweep_members.
    pub(crate) fn expire(
        directory: &Path,
        observed: u64,
        keep_seconds: u64,
    ) -> io::Result<ExpiredLogs> {
        if !Self::check_directory(directory, false)? {
            return Ok(ExpiredLogs::default());
        }
        let lock_path = directory.join("runtime.lock");
        if !regular(&lock_path)? {
            return Err(invalid("log family has no adopted writer lock"));
        }
        let lock = OpenOptions::new().write(true).open(lock_path)?;
        let acquired = match lock.try_lock() {
            Ok(()) => Ok(Some(lock)),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(error)) => Err(error),
        };
        crate::verified_runtime::with_expiry_lock(acquired, |_guard| {
            let pending =
                Self::clear_pending(directory).map_err(|error| format!("runtime.pending: {error}"));
            crate::verified_runtime::sweep_members(pending, MAX_FILES, |index| {
                let path = Self::member(directory, index);
                Self::expire_member(&path, observed, keep_seconds)
                    .map_err(|error| format!("{}: {error}", path.display()))
            })
        })
    }

    // verus-boundary 7d2cb42b6417959d4dd0b105275edfebc0738b358532595f6a7f2b2e785d915b Provides legacy metadata and generation deadlines, then supplies the path recheck and unlink callbacks to remove_expired.
    fn expire_member(
        path: &Path,
        observed: u64,
        keep_seconds: u64,
    ) -> io::Result<crate::verified_runtime::MemberExpiry> {
        use crate::verified_runtime::MemberExpiry;
        if !regular(path)? {
            return Ok(MemberExpiry::Kept);
        }
        let file = File::open(path)?;
        let metadata = file.metadata()?;
        let expired = match Self::generation(&file)? {
            Some(generation) => generation_expired(generation.deadline, observed),
            None => {
                let born = metadata
                    .created()?
                    .duration_since(UNIX_EPOCH)
                    .map_err(io::Error::other)?
                    .as_secs();
                let deadline = generation_deadline(born, keep_seconds)
                    .ok_or_else(|| invalid("legacy log deadline exceeds supported time range"))?;
                let length = metadata.len();
                if !legacy_expiry(deadline, observed, length, || {
                    Self::complete_legacy_log(&file, length)
                })? {
                    return Ok(MemberExpiry::Legacy);
                }
                true
            }
        };
        let removed = remove_expired(
            expired,
            || {
                // All adopted writers and maintenance hold the family lock. Recheck
                // the opened generation before removing its directory entry.
                let current = fs::symlink_metadata(path)?;
                #[cfg(unix)]
                let same_node = || {
                    use std::os::unix::fs::MetadataExt;
                    matching_node(current.dev(), metadata.dev(), || {
                        (current.ino(), metadata.ino())
                    })
                };
                #[cfg(not(unix))]
                let same_node = || true;
                expiration_identity(
                    current.is_file(),
                    || (current.len(), metadata.len()),
                    || matching_modified(current.modified(), || metadata.modified(), |a, b| a == b),
                    || {
                        matching_birth(current.created().ok(), metadata.created().ok(), |a, b| {
                            a == b
                        })
                    },
                    same_node,
                )
            },
            || invalid("log member changed during expiration"),
            || invalid("log member was replaced during expiration"),
            || fs::remove_file(path),
        )?;
        if removed {
            return Ok(MemberExpiry::Removed);
        }
        Ok(MemberExpiry::Kept)
    }

    // verus-boundary 618d8dd4e503fd87de838498972ea1fea7195895a8019f4cc6172d79ea6018b2 Rewinds the native file and supplies bounded line reads and Serde decoding to scan_legacy_rows.
    fn complete_legacy_log(mut file: &File, length: u64) -> io::Result<bool> {
        use std::io::Seek;

        // The header advanced this open file description. Validate exactly the
        // observed extent and reuse one line buffer for the entire scan.
        file.rewind()?;
        let mut input = (BufReader::new(file.take(length)), Vec::new());
        scan_legacy_rows(&mut input, length, |input| {
            let (reader, row) = &mut *input;
            row.clear();
            let observed = reader.read_until(b'\n', row).map(|_| {
                legacy_row(
                    row,
                    |bytes| serde_json::from_slice::<crate::logging::LogRecord>(bytes).is_ok(),
                    || reader.get_ref().limit(),
                )
            });
            (input, observed)
        })
    }
}

#[cfg(not(verus_keep_ghost))]
impl Write for RollingFile {
    // verus-boundary 305c4e4b2c7a8b5e6f27b7bb01e8925f910c6fe8161e3abef63b87a3f91ae6a7 Holds the OS lock through open_for_append, rotation, reopen and append_record.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        use crate::verified_rolling::writing::{WriteRoute, write_route};
        match write_route(bytes.len() as u64, self.max_bytes, self.keep_seconds) {
            WriteRoute::Empty => return Ok(0),
            WriteRoute::Reject => {
                return Err(invalid(
                    "log record exceeds max_bytes; record was not written",
                ));
            }
            WriteRoute::Expiring(seconds) => {
                let _lock = self.lock()?;
                return self.write_expiring(bytes, seconds);
            }
            WriteRoute::Plain => {}
        }
        let _lock = self.lock()?;
        let path = self.path(0);
        // Reopen under the lock after rotation to avoid appending to an old inode.
        let file = crate::verified_rolling::writing::open_for_append(
            regular(&path),
            self.max_bytes,
            bytes.len() as u64,
            || fs::metadata(&path).map(|metadata| metadata.len()),
            || self.rotate(),
            || OpenOptions::new().append(true).create(true).open(&path),
        )?;
        Self::append_record(file, bytes)
    }

    // verus-boundary 59b864887d118afab03a745e4e66878bb5f8ed718132c9e84d489cfba16b98b1 Implements std::io::Write with no persistent buffer because each write flushes its own file.
    fn flush(&mut self) -> io::Result<()> {
        // There is no userspace buffer or persistent file handle. No fsync claim is made.
        Ok(())
    }
}
