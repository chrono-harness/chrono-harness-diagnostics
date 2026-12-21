#![allow(unexpected_cfgs)]
#[cfg(verus_keep_ghost)]
use super::policy::owner;
#[cfg(not(verus_keep_ghost))]
use chrono_diagnostics::{rolling as owner, verus};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
#[cfg(verus_keep_ghost)]
use vstd::vpanic as panic;

verus! {
fn expect_generation(condition: bool)
    requires condition,
{
    if !condition { panic!(); }
}

#[cfg_attr(not(verus_keep_ghost), test)]
fn a_log_generation_expires_at_its_original_deadline() {
    let deadline = owner::generation_deadline(100, 24);
    expect_generation(deadline == Some(124));
    expect_generation(!owner::generation_expired(124, 123));
    expect_generation(owner::generation_expired(124, 124));
    expect_generation(owner::generation_expired(124, 125));
    expect_generation(owner::generation_deadline(100, 0).is_none());
    expect_generation(owner::generation_deadline(u64::MAX - 1, 2).is_none());
    expect_generation(owner::generation_deadline(u64::MAX - 1, 1) == Some(u64::MAX));
}

#[cfg_attr(not(verus_keep_ghost), test)]
fn legacy_expiry_observes_the_window_and_bounded_length() {
    let fail = || -> (r: Result<bool, u8>) ensures r == Err::<bool, u8>(7), { Err(7) };
    let complete = || -> (r: Result<bool, u8>) ensures r == Ok::<bool, u8>(true), { Ok(true) };
    let cap = 64u64 * 1024 * 1024;
    expect_generation(matches!(owner::legacy_expiry(100, 99, 1, fail), Ok(false)));
    expect_generation(matches!(owner::legacy_expiry(100, 100, 0, fail), Ok(false)));
    expect_generation(matches!(owner::legacy_expiry(100, 101, cap + 1, fail), Ok(false)));
    expect_generation(matches!(owner::legacy_expiry(100, 100, cap, complete), Ok(true)));
    expect_generation(matches!(owner::legacy_expiry(100, 101, 1, fail), Err(7)));
}

#[cfg_attr(not(verus_keep_ghost), test)]
fn legacy_rows_require_a_newline_and_a_decoded_record() {
    use owner::LegacyRead::{End, Invalid, Record};
    let accepts = |_row: &[u8]| -> (r: bool) ensures r, { true };
    let rejects = |_row: &[u8]| -> (r: bool) ensures !r, { false };
    let limit = || -> (n: u64) ensures n == 3, { 3 };
    expect_generation(matches!(owner::legacy_row(&[], accepts, limit), End(3)));
    expect_generation(matches!(owner::legacy_row(&[65], accepts, limit), Invalid));
    expect_generation(matches!(owner::legacy_row(&[65, 10], rejects, limit), Invalid));
    expect_generation(matches!(owner::legacy_row(&[65, 10], accepts, limit), Record(2)));
}

proof fn observed_legacy_step<F: Fn(u8) -> (u8, Result<owner::LegacyRead, u8>)>(
    read: F, state: u8, next: u8, row: Result<owner::LegacyRead, u8>, left: u64,
    out: Result<bool, u8>,
)
    requires owner::legacy_result(state, left, read, out),
        forall|s: (u8, Result<owner::LegacyRead, u8>)| #[trigger] read.ensures((state,), s)
            ==> s == (next, row),
    ensures match row {
        Err(e) => out == Err::<bool, u8>(e),
        Ok(owner::LegacyRead::End(n)) => out == Ok::<bool, u8>(left == 0 && n == 0),
        Ok(owner::LegacyRead::Invalid) => out == Ok::<bool, u8>(false),
        Ok(owner::LegacyRead::Record(n)) => if 0 < n <= left {
            owner::legacy_result(next, (left - n) as u64, read, out)
        } else { out == Ok::<bool, u8>(false) },
    },
{
    let s = choose|s: (u8, Result<owner::LegacyRead, u8>)| #[trigger] read.ensures((state,), s)
        && match s.1 {
            Err(e) => out == Err::<bool, u8>(e),
            Ok(owner::LegacyRead::End(n)) => out == Ok::<bool, u8>(left == 0 && n == 0),
            Ok(owner::LegacyRead::Invalid) => out == Ok::<bool, u8>(false),
            Ok(owner::LegacyRead::Record(n)) => if 0 < n <= left {
                owner::legacy_result(s.0, (left - n) as u64, read, out)
            } else { out == Ok::<bool, u8>(false) },
        };
    assert(s == (next, row));
}

// The first read delivers two bytes. The second observation may accept another
// record, reject it, end early or fail. The third must be EOF for success.
fn two_legacy_rows(second: Result<owner::LegacyRead, u8>, limit: u64, length: u64)
    -> (r: Result<bool, u8>)
    requires length >= 2,
    ensures r == match second {
        Err(e) => Err(e),
        Ok(owner::LegacyRead::Invalid) => Ok(false),
        Ok(owner::LegacyRead::End(n)) => Ok(length == 2 && n == 0),
        Ok(owner::LegacyRead::Record(n)) => Ok(n > 0 && 2 + n as int == length && limit == 0),
    },
{
    use owner::LegacyRead::{End, Record};
    let read = |index: u8| -> (r: (u8, Result<owner::LegacyRead, u8>))
        ensures r == if index == 0 { (1u8, Ok(Record(2))) }
            else if index == 1 { (2u8, second) } else { (3u8, Ok(End(limit))) },
    {
        if index == 0 { (1, Ok(Record(2))) }
        else if index == 1 { (2, second) } else { (3, Ok(End(limit))) }
    };
    let r = owner::scan_legacy_rows(0, length, read);
    proof {
        observed_legacy_step(read, 0, 1, Ok(Record(2)), length, r);
        observed_legacy_step(read, 1, 2, second, (length - 2) as u64, r);
        if let Ok(Record(n)) = second {
            if 0 < n <= length - 2 {
                observed_legacy_step(read, 2, 3, Ok(End(limit)), (length - 2 - n) as u64, r);
            }
        }
    }
    r
}

#[cfg_attr(not(verus_keep_ghost), test)]
fn legacy_scan_retains_the_first_failure_and_requires_exact_eof() {
    use owner::LegacyRead::{End, Invalid, Record};
    expect_generation(matches!(two_legacy_rows(Ok(Record(3)), 0, 5), Ok(true)));
    expect_generation(matches!(two_legacy_rows(Ok(Record(3)), 1, 5), Ok(false)));
    expect_generation(matches!(two_legacy_rows(Ok(Record(3)), 0, 4), Ok(false)));
    expect_generation(matches!(two_legacy_rows(Ok(Record(3)), 0, 6), Ok(false)));
    expect_generation(matches!(two_legacy_rows(Ok(Record(0)), 0, 2), Ok(false)));
    expect_generation(matches!(two_legacy_rows(Ok(End(0)), 0, 2), Ok(true)));
    expect_generation(matches!(two_legacy_rows(Ok(End(1)), 0, 2), Ok(false)));
    expect_generation(matches!(two_legacy_rows(Ok(Invalid), 0, 4), Ok(false)));
    expect_generation(matches!(two_legacy_rows(Err(9), 0, 4), Err(9)));
}

/// Require the same result for every completed observation, including an
/// original timestamp error that lower-priority mismatches must not hide.
fn recheck_case(regular: bool, current: u64, opened: u64, modified: Result<bool, u8>,
                birth: bool, node: bool) -> (out: Result<owner::ExpirationIdentity, u8>)
    ensures out == if !regular || current != opened {
        Ok::<_, u8>(owner::ExpirationIdentity::Changed)
    } else {
        match modified {
            Err(e) => Err(e),
            Ok(false) => Ok(owner::ExpirationIdentity::Changed),
            Ok(true) if !birth => Ok(owner::ExpirationIdentity::Changed),
            Ok(true) if !node => Ok(owner::ExpirationIdentity::Replaced),
            Ok(true) => Ok(owner::ExpirationIdentity::Same),
        }
    },
{
    let lengths = || -> (pair: (u64, u64)) ensures pair == (current, opened), { (current, opened) };
    let time = || -> (result: Result<bool, u8>) ensures result == modified, { modified };
    let creation = || -> (result: bool) ensures result == birth, { birth };
    let identity = || -> (result: bool) ensures result == node, { node };
    owner::expiration_identity(regular, lengths, time, creation, identity)
}

#[cfg_attr(not(verus_keep_ghost), test)]
fn removal_requires_each_observation_and_preserves_the_first_error() {
    use owner::ExpirationIdentity::{Changed, Replaced, Same};
    expect_generation(matches!(recheck_case(false, 1, 1, Err(9), false, false), Ok(Changed)));
    expect_generation(matches!(recheck_case(true, 0, u64::MAX, Err(9), true, true), Ok(Changed)));
    expect_generation(matches!(recheck_case(true, 1, 1, Err(9), false, false), Err(9)));
    expect_generation(matches!(recheck_case(true, 1, 1, Ok(false), true, false), Ok(Changed)));
    expect_generation(matches!(recheck_case(true, 1, 1, Ok(true), false, false), Ok(Changed)));
    expect_generation(matches!(recheck_case(true, 1, 1, Ok(true), true, false), Ok(Replaced)));
    expect_generation(matches!(recheck_case(true, u64::MAX, u64::MAX, Ok(true), true, true), Ok(Same)));
}

#[cfg_attr(not(verus_keep_ghost), test)]
fn timestamp_errors_optional_birth_and_unix_identity_use_their_observed_values() {
    let equal = |a: u64, b: u64| -> (same: bool) ensures same == (a == b), { a == b };
    let unreadable = || -> (out: Result<u64, u8>) ensures out == Err::<u64, u8>(7), { Err(7) };
    let read = || -> (out: Result<u64, u8>) ensures out == Ok::<u64, u8>(4), { Ok(4) };
    expect_generation(matches!(owner::matching_modified(Err(3), unreadable, equal), Err(3)));
    expect_generation(matches!(owner::matching_modified(Ok(4), unreadable, equal), Err(7)));
    expect_generation(matches!(owner::matching_modified(Ok(4), read, equal), Ok(true)));
    expect_generation(matches!(owner::matching_modified(Ok(5), read, equal), Ok(false)));
    expect_generation(owner::matching_birth(None, None, equal));
    expect_generation(!owner::matching_birth(None, Some(4), equal));
    expect_generation(!owner::matching_birth(Some(4), None, equal));
    expect_generation(owner::matching_birth(Some(4), Some(4), equal));
    expect_generation(!owner::matching_birth(Some(4), Some(5), equal));
    let same = || -> (out: (u64,u64)) ensures out == (8u64,8u64), { (8,8) };
    let other = || -> (out: (u64,u64)) ensures out == (8u64,9u64), { (8,9) };
    expect_generation(owner::matching_node(1, 1, same));
    expect_generation(!owner::matching_node(1, 2, same));
    expect_generation(!owner::matching_node(1, 1, other));
}

#[cfg_attr(not(verus_keep_ghost), test)]
fn only_writer_prefixes_can_be_removed() {
    expect_generation(owner::staged_deadline(None) == 1);
    expect_generation(owner::staged_deadline(Some(0)) == 1);
    expect_generation(owner::staged_deadline(Some(u64::MAX)) == u64::MAX);
    let header = [123u8, 125u8, 10u8];
    expect_generation(owner::staged_header_matches(&[], &header));
    expect_generation(owner::staged_header_matches(&[123u8], &header));
    expect_generation(owner::staged_header_matches(&header, &header));
    expect_generation(!owner::staged_header_matches(&[123u8, 10u8], &header));
    expect_generation(!owner::staged_header_matches(&[123u8, 125u8, 10u8, 0u8], &header));
}

}

#[cfg(not(verus_keep_ghost))]
#[test]
fn legacy_inspection_stops_before_unneeded_io_and_decoding() {
    use owner::LegacyRead::{End, Invalid, Record};
    use std::cell::Cell;

    for (observed, length) in [(9, 1), (10, 0), (10, 64 * 1024 * 1024 + 1)] {
        assert_eq!(
            owner::legacy_expiry::<u8, _>(10, observed, length, || panic!("unexpected rewind")),
            Ok(false)
        );
    }
    assert!(matches!(
        owner::legacy_row(
            b"{}",
            |_| panic!("unexpected decode"),
            || panic!("unexpected EOF")
        ),
        Invalid
    ));
    for (second, expected, count) in [
        (Ok(Invalid), Ok(false), 2),
        (Err(9u8), Err(9), 2),
        (Ok(End(1)), Ok(false), 2),
        (Ok(Record(2)), Ok(true), 3),
    ] {
        let reads = Cell::new(0);
        let result = owner::scan_legacy_rows((), 4, |()| {
            reads.set(reads.get() + 1);
            let row = match reads.get() {
                1 => Ok(Record(2)),
                2 => second,
                3 => Ok(End(0)),
                _ => panic!("unexpected read after EOF"),
            };
            ((), row)
        });
        assert_eq!(result, expected);
        assert_eq!(reads.get(), count);
    }
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn unlink_runs_only_after_the_matching_expiration_observation() {
    use owner::ExpirationIdentity::{Changed, Replaced, Same};
    use std::cell::Cell;

    for (due, identity, expected, calls) in [
        (false, Ok(Same), Ok(false), 0),
        (true, Err(1u8), Err(1), 1),
        (true, Ok(Changed), Err(2), 1),
        (true, Ok(Replaced), Err(3), 1),
        (true, Ok(Same), Err(4), 2),
    ] {
        let observed = Cell::new(0);
        let outcome = owner::remove_expired(
            due,
            || {
                assert_eq!(observed.replace(1), 0);
                identity
            },
            || 2,
            || 3,
            || {
                assert_eq!(observed.replace(2), 1);
                Err(4)
            },
        );
        assert_eq!(outcome, expected);
        assert_eq!(observed.get(), calls);
    }
    assert_eq!(
        owner::remove_expired(true, || Ok(Same), || 2, || 3, || Ok(())),
        Ok(true)
    );
    for (bytes, expected, removed) in [
        (&b"ab"[..], Err(2), true),
        (&b"ax"[..], Err(1), false),
        (&b"abcd"[..], Err(1), false),
    ] {
        let mut attempted = false;
        let result = owner::remove_staged(
            bytes,
            b"abc",
            || 1,
            || {
                attempted = true;
                Err(2)
            },
        );
        assert_eq!(result, expected);
        assert_eq!(attempted, removed);
    }
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn expiration_stops_reading_after_the_first_mismatch_or_error() {
    use std::cell::RefCell;
    // A later metadata read can fail. Its outcome must not replace an earlier
    // mismatch or an error from the current path.
    let stages = [
        "length",
        "current mtime",
        "open mtime",
        "birth",
        "device",
        "inode",
    ];
    for stop in 0..=stages.len() {
        let reads = RefCell::new(Vec::new());
        let record = |name| reads.borrow_mut().push(name);
        let _result = owner::expiration_identity(
            stop > 0,
            || {
                record("length");
                (0, u64::from(stop == 1))
            },
            || {
                record("current mtime");
                owner::matching_modified(
                    if stop == 2 {
                        Err("current error")
                    } else {
                        Ok(0)
                    },
                    || {
                        record("open mtime");
                        if stop == 3 { Err("open error") } else { Ok(0) }
                    },
                    |a, b| a == b,
                )
            },
            || {
                record("birth");
                stop != 4
            },
            || {
                record("device");
                owner::matching_node(0, u64::from(stop == 5), || {
                    record("inode");
                    (0, 0)
                })
            },
        );
        assert_eq!(*reads.borrow(), stages[..stop]);
    }
}

#[cfg(not(verus_keep_ghost))]
use chrono_diagnostics::{rolling::RollingFile, runtime};
#[cfg(not(verus_keep_ghost))]
use serde_json::{Value, json};
#[cfg(not(verus_keep_ghost))]
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

#[cfg(not(verus_keep_ghost))]
static NEXT: AtomicU64 = AtomicU64::new(0);
#[cfg(not(verus_keep_ghost))]
struct Fixture(PathBuf);
#[cfg(not(verus_keep_ghost))]
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "chrono-rolling-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(fs::canonicalize(path).unwrap())
    }
    fn policy(&self, max_bytes: u64, max_files: usize, level: &str) {
        fs::create_dir_all(self.0.join(".chrono-harness")).unwrap();
        fs::write(
            self.0.join(runtime::CONFIG_PATH),
            serde_json::to_vec(&json!({
                "schema":"chrono-runtime-logging/v1", "level":level,
                "directory":".chrono-harness/state/logs/", "max_bytes":max_bytes,
                "max_files":max_files,"stderr":false,
            }))
            .unwrap(),
        )
        .unwrap();
    }
}
#[cfg(not(verus_keep_ghost))]
impl Drop for Fixture {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
}
#[cfg(not(verus_keep_ghost))]
fn records(directory: &Path) -> Vec<Value> {
    let mut records = Vec::new();
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "jsonl") {
            let bytes = fs::read(path).unwrap();
            assert!(bytes.ends_with(b"\n"));
            records.extend(
                std::str::from_utf8(&bytes)
                    .unwrap()
                    .lines()
                    .map(|line| serde_json::from_str::<Value>(line).unwrap()),
            );
        }
    }
    records
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn exact_boundary_rotation_restart_and_reduced_retention() {
    let fixture = Fixture::new();
    let row = b"{\"message\":\"hello\"}\n";
    let mut writer = RollingFile::open(&fixture.0, row.len() as u64 * 2, 3).unwrap();
    for _ in 0..2 {
        writer.write_all(row).unwrap();
    }
    assert!(!fixture.0.join("runtime.1.jsonl").exists());
    for _ in 0..7 {
        writer.write_all(row).unwrap();
    }
    assert_eq!(fs::read(fixture.0.join("runtime.jsonl")).unwrap(), row);
    assert_eq!(records(&fixture.0).len(), 5);
    drop(writer);
    let mut reopened = RollingFile::open(&fixture.0, row.len() as u64 * 2, 3).unwrap();
    reopened.write_all(row).unwrap();
    assert_eq!(records(&fixture.0).len(), 6);
    fs::write(fixture.0.join("unrelated.txt"), b"keep").unwrap();
    let mut single = RollingFile::open(&fixture.0, row.len() as u64, 1).unwrap();
    single.write_all(row).unwrap();
    assert_eq!(records(&fixture.0).len(), 1);
    assert_eq!(fs::read(fixture.0.join("unrelated.txt")).unwrap(), b"keep");
    assert!(!fixture.0.join("runtime.1.jsonl").exists());
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn oversized_record_and_invalid_limits_preserve_existing_bytes() {
    let fixture = Fixture::new();
    assert!(RollingFile::open(&fixture.0, 0, 2).is_err());
    assert!(RollingFile::open(&fixture.0, 100, 0).is_err());
    assert!(RollingFile::open(&fixture.0, 100, 65).is_err());
    let mut writer = RollingFile::open(&fixture.0, 10, 2).unwrap();
    writer.write_all(b"{}\n").unwrap();
    let error = writer.write_all(b"record too large\n").unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(fs::read(fixture.0.join("runtime.jsonl")).unwrap(), b"{}\n");
    assert!(!fixture.0.join("runtime.1.jsonl").exists());
}

#[cfg(unix)]
#[cfg(not(verus_keep_ghost))]
#[test]
fn aliases_and_unknown_member_types_are_preserved() {
    use std::os::unix::fs::symlink;
    let fixture = Fixture::new();
    let real = fixture.0.join("real");
    fs::create_dir(&real).unwrap();
    symlink(&real, fixture.0.join("alias")).unwrap();
    assert!(RollingFile::open(&fixture.0.join("alias/logs"), 100, 2).is_err());
    fs::write(fixture.0.join("original"), b"keep").unwrap();
    symlink(fixture.0.join("original"), real.join("runtime.1.jsonl")).unwrap();
    assert!(RollingFile::open(&real, 100, 1).is_err());
    assert_eq!(fs::read(fixture.0.join("original")).unwrap(), b"keep");
    fs::remove_file(real.join("runtime.1.jsonl")).unwrap();
    let mut writer = RollingFile::open(&real, 3, 2).unwrap();
    writer.write_all(b"{}\n").unwrap();
    fs::create_dir(real.join("runtime.1.jsonl")).unwrap();
    assert!(writer.write_all(b"{}\n").is_err());
    assert_eq!(fs::read(real.join("runtime.jsonl")).unwrap(), b"{}\n");
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn configured_logger_preserves_json_fields_filtering_and_failure_records() {
    let fixture = Fixture::new();
    assert!(
        runtime::configured_logger(&fixture.0, "fixture", io::sink())
            .unwrap()
            .is_none()
    );
    fixture.policy(4096, 3, "info");
    let logger = runtime::configured_logger(&fixture.0, "fixture", io::sink())
        .unwrap()
        .unwrap();
    logger.run(|| {
        let span = tracing::info_span!("operation", request_id = "r-1");
        let _entered = span.enter();
        tracing::debug!(event_id = "hidden", "debug detail");
        tracing::info!(event_id = "operation.started", "正常运行");
        chrono_diagnostics::logging::failure(
            "operation.failed",
            "failed",
            &chrono_diagnostics::error::Failure::new("E_FIXTURE", "original").record(),
        )
        .unwrap();
    });
    logger.finish().unwrap();
    let rows = records(&fixture.0.join(".chrono-harness/state/logs"));
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["producer"], "fixture");
    assert_eq!(rows[0]["context"]["request_id"], "r-1");
    assert_eq!(rows[1]["error"]["error"]["code"], "E_FIXTURE");
    fixture.policy(1, 1, "info");
    let logger = runtime::configured_logger(&fixture.0, "fixture", io::sink())
        .unwrap()
        .unwrap();
    logger.run(|| tracing::info!("too large"));
    let failures = logger.finish().unwrap_err();
    assert!(!failures.is_empty());
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn idle_runtime_logs_expire_at_their_creation_deadline() {
    let fixture = Fixture::new();
    fixture.policy(4096, 3, "info");
    let config = fixture.0.join(runtime::CONFIG_PATH);
    let mut policy: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    policy["directory"] = json!(".chrono-harness/logs/");
    policy["keep_seconds"] = json!(86400);
    fs::write(&config, serde_json::to_vec(&policy).unwrap()).unwrap();
    let directory = fixture.0.join(".chrono-harness/logs");
    let current = directory.join("runtime.jsonl");
    let logger = runtime::configured_logger(&fixture.0, "fixture", io::sink())
        .unwrap()
        .unwrap();
    logger.run(|| tracing::info!(event_id = "old.entry", "first entry"));
    logger.finish().unwrap();
    assert!(!fixture.0.join(".chrono-harness/state").exists());
    let rows = records(&directory);
    let deadline = rows[0]["deadline"].as_u64().unwrap();
    assert_eq!(rows[0]["schema"], "chrono-runtime-log-generation/v1");
    assert_eq!(rows[1]["event"], "old.entry");

    policy["keep_seconds"] = json!(172800);
    fs::write(&config, serde_json::to_vec(&policy).unwrap()).unwrap();
    let logger = runtime::configured_logger(&fixture.0, "fixture", io::sink())
        .unwrap()
        .unwrap();
    logger.run(|| tracing::info!(event_id = "new.entry", "second entry"));
    logger.finish().unwrap();
    assert_eq!(records(&directory)[0]["deadline"], deadline);
    let legacy = directory.join("runtime.2.jsonl");
    fs::write(&legacy, b"{\"schema\":\"chrono-log/v1\"}\n").unwrap();
    let staged = directory.join("runtime.pending");
    let partial_header = b"{\"schema\":\"chrono-runtime-log-gener";
    fs::write(&staged, partial_header).unwrap();

    let held = fs::OpenOptions::new()
        .write(true)
        .open(directory.join("runtime.lock"))
        .unwrap();
    held.lock().unwrap();
    let report = runtime::maintain_at(&fixture.0, deadline).unwrap().unwrap();
    assert!(report.busy);
    assert!(current.exists());
    assert!(report.errors.is_empty());
    assert_eq!(fs::read(&staged).unwrap(), partial_header);
    held.unlock().unwrap();

    let report = runtime::maintain_at(&fixture.0, deadline - 1)
        .unwrap()
        .unwrap();
    assert!(!report.busy);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.removed, 0);
    assert!(current.exists());
    assert!(!staged.exists());
    let report = runtime::maintain_at(&fixture.0, deadline).unwrap().unwrap();
    assert_eq!(report.removed, 1);
    assert_eq!(report.legacy, 1);
    assert!(!current.exists());
    assert!(legacy.exists());
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn maintenance_keeps_error_order_and_reaches_the_last_member() {
    let fixture = Fixture::new();
    fixture.policy(4096, 3, "info");
    let config = fixture.0.join(runtime::CONFIG_PATH);
    let mut policy: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    policy["keep_seconds"] = json!(86400);
    fs::write(config, serde_json::to_vec(&policy).unwrap()).unwrap();
    let directory = fixture.0.join(".chrono-harness/state/logs");
    fs::create_dir_all(&directory).unwrap();
    fs::File::create(directory.join("runtime.lock")).unwrap();
    let pending = directory.join("runtime.pending");
    fs::write(&pending, b"unknown").unwrap();
    let first = directory.join("runtime.jsonl");
    let next = directory.join("runtime.2.jsonl");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&next).unwrap();
    let legacy = directory.join("runtime.1.jsonl");
    fs::write(&legacy, b"old\n").unwrap();
    let last = directory.join("runtime.63.jsonl");
    fs::write(
        &last,
        b"{\"schema\":\"chrono-runtime-log-generation/v1\",\"deadline\":1}\n",
    )
    .unwrap();

    let report = runtime::maintain_at(&fixture.0, 1).unwrap().unwrap();
    assert!(!report.busy);
    assert_eq!((report.removed, report.legacy), (1, 1));
    assert_eq!(report.errors.len(), 3, "{:?}", report.errors);
    assert!(report.errors[0].starts_with("runtime.pending: "));
    assert!(report.errors[1].starts_with(&format!("{}: ", first.display())));
    assert!(report.errors[2].starts_with(&format!("{}: ", next.display())));
    assert_eq!(fs::read(pending).unwrap(), b"unknown");
    assert_eq!(fs::read(legacy).unwrap(), b"old\n");
    assert!(first.is_dir() && next.is_dir());
    assert!(!last.try_exists().unwrap());
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn both_cleanup_paths_preserve_unknown_staging_bytes() {
    let fixture = Fixture::new();
    fixture.policy(4096, 3, "info");
    let config = fixture.0.join(runtime::CONFIG_PATH);
    let mut policy: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    policy["keep_seconds"] = json!(86400);
    fs::write(config, serde_json::to_vec(&policy).unwrap()).unwrap();
    let directory = fixture.0.join(".chrono-harness/state/logs");
    let logger = runtime::configured_logger(&fixture.0, "fixture", io::sink())
        .unwrap()
        .unwrap();
    logger.run(|| tracing::info!("create the adopted log family"));
    logger.finish().unwrap();

    let pending = directory.join("runtime.pending");
    let member = directory.join("runtime.jsonl");
    let lock = fs::File::options()
        .write(true)
        .open(directory.join("runtime.lock"))
        .unwrap();
    let header = |deadline: u64| {
        format!("{{\"schema\":\"chrono-runtime-log-generation/v1\",\"deadline\":{deadline}}}\n")
    };
    for deadline in [1, 10, 86400, u64::MAX] {
        let valid = header(deadline);
        for cut in 0..=valid.len() {
            // Stage under the writer's lock and hand the idle family to maintenance.
            lock.lock().unwrap();
            fs::write(&pending, &valid.as_bytes()[..cut]).unwrap();
            lock.unlock().unwrap();
            let report = runtime::maintain_at(&fixture.0, 1).unwrap().unwrap();
            let exists = pending.try_exists().unwrap();
            assert!(
                !report.busy && report.errors.is_empty() && !exists,
                "deadline={deadline}, cut={cut}, busy={}, errors={:?}, pending={exists}",
                report.busy,
                report.errors
            );
        }
    }
    let prefix = r#"{"schema":"chrono-runtime-log-generation/v1""#;
    for bad in [
        format!("{prefix}wrong"),
        format!("{prefix},\"deadline\":18446744073709551616}}\n"),
        format!("{prefix},\"deadline\":01}}\n"),
        header(0),
        format!("{}unrelated data\n", header(1)),
    ] {
        lock.lock().unwrap();
        fs::write(&pending, &bad).unwrap();
        fs::write(&member, header(1)).unwrap();
        lock.unlock().unwrap();
        let report = runtime::maintain_at(&fixture.0, 1).unwrap().unwrap();
        assert!(!report.busy, "pending={bad:?}");
        assert_eq!(report.removed, 1);
        assert_eq!(report.errors.len(), 1);
        assert!(report.errors[0].contains("runtime.pending"));
        assert_eq!(fs::read(&pending).unwrap(), bad.as_bytes());
        let logger = runtime::configured_logger(&fixture.0, "fixture", io::sink())
            .unwrap()
            .unwrap();
        logger.run(|| tracing::info!("attempt to write while staging contains unknown bytes"));
        assert!(logger.finish().is_err());
        assert_eq!(fs::read(&pending).unwrap(), bad.as_bytes());
    }
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn maintenance_retires_only_complete_legacy_log_records_after_the_window() {
    let fixture = Fixture::new();
    fixture.policy(4096, 4, "info");
    let logger = runtime::configured_logger(&fixture.0, "fixture", io::sink())
        .unwrap()
        .unwrap();
    logger.run(|| tracing::info!(event_id = "old.entry", "legacy diagnostic"));
    logger.finish().unwrap();
    let directory = fixture.0.join(".chrono-harness/state/logs");
    let current = directory.join("runtime.jsonl");
    let original = fs::read(&current).unwrap();
    let malformed = directory.join("runtime.1.jsonl");
    let mut damaged = original.clone();
    damaged.extend_from_slice(b"{\"schema\":\"chrono-log/v1\"");
    fs::write(&malformed, &damaged).unwrap();
    let unknown = directory.join("runtime.2.jsonl");
    fs::write(&unknown, b"{\"unrelated\":true}\n").unwrap();
    let config = fixture.0.join(runtime::CONFIG_PATH);
    let mut policy: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    policy["keep_seconds"] = json!(86400);
    // Existing generations can be larger than a newly reduced writer limit.
    assert!(original.len() > 128);
    policy["max_bytes"] = json!(128);
    fs::write(&config, serde_json::to_vec(&policy).unwrap()).unwrap();

    let birth = current
        .metadata()
        .unwrap()
        .created()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let report = runtime::maintain_at(&fixture.0, birth + 86399)
        .unwrap()
        .unwrap();
    assert_eq!(report.removed, 0);
    assert_eq!(fs::read(&current).unwrap(), original);
    let lock = fs::File::open(directory.join("runtime.lock")).unwrap();
    lock.lock().unwrap();
    assert!(
        runtime::maintain_at(&fixture.0, birth + 86400)
            .unwrap()
            .unwrap()
            .busy
    );
    assert!(current.exists());
    drop(lock);

    let report = runtime::maintain_at(&fixture.0, birth + 86400)
        .unwrap()
        .unwrap();
    assert_eq!(report.removed, 1);
    assert!(!current.exists());
    assert_eq!(fs::read(&malformed).unwrap(), damaged);
    assert_eq!(fs::read(&unknown).unwrap(), b"{\"unrelated\":true}\n");
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn explicit_library_sink_survives_file_adoption_and_dual_failure_keeps_both_causes() {
    use std::sync::{Arc, Mutex};
    #[derive(Clone)]
    struct Captured(Arc<Mutex<Vec<u8>>>);
    impl Write for Captured {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let fixture = Fixture::new();
    let captured = Captured(Arc::new(Mutex::new(Vec::new())));
    let logger = runtime::logger(
        &fixture.0,
        "fixture",
        tracing::Level::WARN,
        captured.clone(),
    )
    .unwrap();
    logger.run(|| {
        tracing::info!(event_id = "below.default.level", "filtered");
        tracing::warn!(event_id = "original.sink", "retained evidence");
    });
    logger.finish().unwrap();
    let bytes = std::mem::take(&mut *captured.0.lock().unwrap());
    let original: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(original["event"], "original.sink");
    assert!(!fixture.0.join(".chrono-harness/state/logs").exists());
    assert!(
        runtime::maintain_at(&fixture.0, u64::MAX)
            .unwrap()
            .is_none()
    );

    fixture.policy(4096, 2, "info");
    let logger = runtime::logger(
        &fixture.0,
        "fixture",
        tracing::Level::INFO,
        captured.clone(),
    )
    .unwrap();
    logger.run(|| tracing::info!(event_id = "original.sink", "retained evidence"));
    logger.finish().unwrap();
    let original: Value = serde_json::from_slice(&captured.0.lock().unwrap()).unwrap();
    assert_eq!(
        original,
        records(&fixture.0.join(".chrono-harness/state/logs"))[0]
    );
    struct Failed;
    impl Write for Failed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::from_raw_os_error(5))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fixture.policy(1, 2, "info");
    let logger = runtime::logger(&fixture.0, "fixture", tracing::Level::INFO, Failed).unwrap();
    logger.run(|| tracing::error!("both sinks fail"));
    let errors = logger.finish().unwrap_err();
    use chrono_diagnostics::error::RecordedError;
    let node = errors[0].error_node();
    let file = &node.source.as_ref().unwrap().source.as_ref().unwrap();
    assert_eq!(file.code, "E_RUNTIME_LOG");
    assert_eq!(file.related[0].role, "stderr");
    assert_eq!(
        file.related[0].error.source.as_ref().unwrap().native_code,
        Some(5)
    );
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn malformed_and_escaping_policy_is_rejected_before_creating_logs() {
    let fixture = Fixture::new();
    fixture.policy(100, 2, "verbose");
    assert!(runtime::configured_logger(&fixture.0, "fixture", io::sink()).is_err());
    let path = fixture.0.join(runtime::CONFIG_PATH);
    for directory in [
        "../outside/",
        ".chrono-harness/",
        ".chrono-harness/logs-backup/",
        ".chrono-harness/logs/../logs/",
        ".chrono-harness/state/",
        ".chrono-harness/state/../outside/",
        ".chrono-harness/state/./logs/",
        ".chrono-harness/state//logs/",
    ] {
        fixture.policy(100, 2, "info");
        let mut policy: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        policy["directory"] = json!(directory);
        fs::write(&path, serde_json::to_vec(&policy).unwrap()).unwrap();
        assert!(
            runtime::configured_logger(&fixture.0, "fixture", io::sink()).is_err(),
            "{directory}"
        );
    }
    fs::write(&path, b"{\"schema\":").unwrap();
    assert!(runtime::configured_logger(&fixture.0, "fixture", io::sink()).is_err());
    assert!(!fixture.0.join(".chrono-harness/state/logs").exists());

    fixture.policy(4096, 2, "info");
    let existing = fixture.0.join(".chrono-harness/state/logs");
    fs::create_dir_all(&existing).unwrap();
    let original = existing.join("runtime.3.jsonl");
    fs::write(&original, b"preserve bytes").unwrap();
    let mut bytes = fs::read(&path).unwrap();
    bytes.resize(16_384, b' ');
    fs::write(&path, &bytes).unwrap();
    assert!(
        runtime::maintain_at(&fixture.0, u64::MAX)
            .unwrap()
            .is_none()
    );
    assert_eq!(fs::read(&original).unwrap(), b"preserve bytes");
    bytes.push(b' ');
    fs::write(&path, &bytes).unwrap();
    let error = runtime::configured_logger(&fixture.0, "fixture", io::sink())
        .err()
        .unwrap();
    assert!(error.to_string().contains("exceeds 16384 bytes"));
    assert_eq!(fs::read(&original).unwrap(), b"preserve bytes");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let error = runtime::configured_logger(&fixture.0, "fixture", io::sink())
        .err()
        .unwrap();
    assert!(error.to_string().contains("must be a regular file"));
    assert_eq!(fs::read(&original).unwrap(), b"preserve bytes");
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn concurrent_processes_reopen_after_rotation_and_keep_whole_records() {
    let fixture = Fixture::new();
    let helper = env!("CARGO_BIN_EXE_chrono-test-log-writer");
    let mut children = Vec::new();
    for id in 0..4 {
        children.push(
            Command::new(helper)
                .arg(&fixture.0)
                .arg(id.to_string())
                .spawn()
                .unwrap(),
        );
    }
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    let rows = records(&fixture.0);
    assert_eq!(rows.len(), 160);
    let mut ids = rows
        .iter()
        .map(|r| {
            (
                r["producer"].as_str().unwrap().to_owned(),
                r["fields"]["sequence"].as_u64().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), rows.len());
    let logs = fs::read_dir(&fixture.0)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .collect::<Vec<_>>();
    assert!(logs.len() > 1 && logs.len() <= 64);
    for path in logs {
        assert!(fs::metadata(path).unwrap().len() <= 2048);
    }
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn external_cli_reports_its_own_pid_diagnostic_and_exit() {
    let fixture = Fixture::new();
    fixture.policy(65536, 3, "info");
    let mut ready = Vec::new();
    let exit = runtime::cli_events(
        &fixture.0,
        "chrono-inputs",
        "pair",
        4242,
        &b"{\"diagnostic\":\"missing source\"}\n{\"exit_code\":7}\n"[..],
        &mut ready,
    );
    assert_eq!(ready, b"{\"ready\":true}\n");
    assert_eq!(exit, 7);
    let rows = records(&fixture.0.join(".chrono-harness/state/logs"));
    assert_eq!(
        rows.iter()
            .map(|v| v["event"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["cli.started", "cli.diagnostic", "cli.finished"]
    );
    assert!(
        rows.iter()
            .all(|r| r["producer"] == "chrono-inputs" && r["context"]["pid"] == 4242)
    );
    assert_eq!(rows[1]["message"], "missing source");
    assert_eq!(rows[2]["fields"]["exit_code"], 7);
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn command_input_is_not_read_on_failed_ready_or_after_the_first_exit() {
    struct FailedReady(bool);
    impl Write for FailedReady {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.0 {
                Ok(bytes.len())
            } else {
                Err(io::Error::other("write"))
            }
        }
        fn flush(&mut self) -> io::Result<()> {
            assert!(self.0);
            Err(io::Error::other("flush"))
        }
    }
    let fixture = Fixture::new();
    let mut input = &br#"{"exit_code":255}{"exit_code":0}"#[..];
    let original = input;
    for fail_flush in [false, true] {
        assert_eq!(
            runtime::cli_events(
                &fixture.0,
                "cli",
                "test",
                17,
                &mut input,
                FailedReady(fail_flush)
            ),
            2
        );
        assert_eq!(input, original);
    }
    let mut ready = Vec::new();
    assert_eq!(
        runtime::cli_events(&fixture.0, "cli", "test", 17, &mut input, &mut ready),
        255
    );
    assert_eq!(ready, b"{\"ready\":true}\n");
    assert_eq!(input, br#"{"exit_code":0}"#);
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn missing_or_malformed_completion_never_publishes_a_finished_event() {
    for input in [
        "",
        "{\"diagnostic\":\"cut off\"",
        "{\"exit_code\":300}",
        "{\"exit_code\":0,\"unknown\":true}",
    ] {
        let fixture = Fixture::new();
        fixture.policy(65536, 3, "info");
        let mut ready = Vec::new();
        assert_eq!(
            runtime::cli_events(
                &fixture.0,
                "example",
                "work",
                2,
                input.as_bytes(),
                &mut ready
            ),
            2
        );
        assert_eq!(ready, b"{\"ready\":true}\n");
        let rows = records(&fixture.0.join(".chrono-harness/state/logs"));
        assert_eq!(rows[0]["event"], "cli.started");
        assert!(rows.iter().all(|r| r["event"] != "cli.finished"));
    }
}

#[cfg(not(verus_keep_ghost))]
#[test]
fn external_cli_records_producer_spans_and_invalid_bytes_in_the_same_lifecycle() {
    let fixture = Fixture::new();
    fixture.policy(65536, 3, "debug");
    let emitted = [
        serde_json::json!({"event":{"new_call_site":{"id":1,"kind":"span","name":"attempt","level":"info","target":"cache","fields":["attempt","child_pid"]}}}),
        serde_json::json!({"event":{"new_call_site":{"id":2,"kind":"event","name":"run","level":"debug","target":"cache","fields":["event_id"]}}}),
        serde_json::json!({"event":{"new_span":{"id":11,"metadata_id":1,"values":{"attempt":{"string":"first"},"child_pid":{"u_int":17319}}}}}),
        serde_json::json!({"event":{"span_entered":{"id":11}}}),
        serde_json::json!({"event":{"new_event":{"metadata_id":2,"values":{"event_id":{"string":"cache.probe"}}}}}),
        serde_json::json!({"event":{"span_exited":{"id":11}}}),
        serde_json::json!({"invalid_argument":{"argv_index":2,"bytes":[201,255]}}),
        serde_json::json!({"exit_code":2}),
    ];
    let mut input = Vec::new();
    for item in emitted {
        serde_json::to_writer(&mut input, &item).unwrap();
        input.push(b'\n');
    }
    let mut ready = Vec::new();
    assert_eq!(
        runtime::cli_events(
            &fixture.0,
            "chrono-cache",
            "plan",
            7543,
            input.as_slice(),
            &mut ready
        ),
        2
    );
    let rows = records(&fixture.0.join(".chrono-harness/state/logs"));
    assert_eq!(
        rows.iter()
            .map(|row| row["event"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "cli.started",
            "cache.probe",
            "cli.invalid_argument",
            "cli.finished"
        ]
    );
    assert_eq!(rows[1]["context"]["pid"], 7543);
    assert_eq!(rows[1]["context"]["attempt"], "first");
    assert_eq!(rows[1]["context"]["child_pid"], 17319);
    assert_eq!(
        rows[2]["error"]["error"]["context"]["argument_bytes"],
        serde_json::json!([201, 255])
    );
    assert_eq!(rows[2]["error"]["error"]["context"]["argv_index"], 2);
}
