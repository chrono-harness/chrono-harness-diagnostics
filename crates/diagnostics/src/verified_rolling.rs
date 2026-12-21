//! 日志容量、成员结果及采用和轮转顺序的同源定义。
#[cfg(not(verus_keep_ghost))]
use crate::rolling as owner;
#[cfg(not(verus_keep_ghost))]
use crate::verus;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
#[path = "rolling.rs"]
pub mod owner;

verus! {

pub const MAX_FILES: usize = 64;

pub fn visit_directory<E, C>(present: Result<bool, E>, create: bool, create_one: C)
    -> (out: Result<bool, E>)
    where C: FnOnce() -> Result<(), E>,
    requires create_one.requires(()),
    ensures match present {
        Err(error) => out == Err::<bool, E>(error),
        Ok(true) => out == Ok::<bool, E>(true),
        Ok(false) => if create {
            match out {
                Ok(found) => found && create_one.ensures((), Ok::<(), E>(())),
                Err(error) => create_one.ensures((), Err::<(), E>(error)),
            }
        } else { out == Ok::<bool, E>(false) },
    },
{
    match present {
        Err(error) => Err(error),
        Ok(true) => Ok(true),
        Ok(false) => {
            if !create { return Ok(false); }
            let created = create_one();
            match created {
                Ok(success) => {
                    assert(success == ());
                    Ok(true)
                },
                Err(error) => Err(error),
            }
        },
    }
}

/// An AlreadyExists race is accepted only if the fresh metadata still describes a directory.
pub fn finish_directory_create<E, A, M>(
    created: Result<(), E>, already_exists: A, metadata_is_directory: M,
) -> (out: Result<(), E>)
    where A: FnOnce(&E) -> bool, M: FnOnce() -> Result<bool, E>,
    requires (forall|error: &E| already_exists.requires((error,))),
        metadata_is_directory.requires(()),
    ensures match created {
        Ok(()) => out == Ok::<(), E>(()),
        Err(error) => (already_exists.ensures((&error,), false) && out == Err::<(), E>(error))
            || (already_exists.ensures((&error,), true) && match out {
                Ok(()) => metadata_is_directory.ensures((), Ok::<bool, E>(true)),
                Err(observed) => (observed == error
                    && metadata_is_directory.ensures((), Ok::<bool, E>(false)))
                    || metadata_is_directory.ensures((), Err::<bool, E>(observed)),
            }),
    },
{
    match created {
        Ok(()) => Ok(()),
        Err(error) => {
            if !already_exists(&error) {
                return Err(error);
            }
            match metadata_is_directory() {
                Ok(true) => Ok(()),
                Ok(false) => Err(error),
                Err(recheck) => Err(recheck),
            }
        },
    }
}

#[derive(PartialEq, Eq)]
pub enum HeaderKind { Legacy, Incomplete, Decode }

pub fn generation_header_kind(header: &[u8], generation_prefix: &[u8])
    -> (kind: HeaderKind)
    ensures kind == (
        if generation_prefix.len() > header.len()
            || exists|i: int| 0 <= i < generation_prefix.len() && generation_prefix[i] != header[i]
        { HeaderKind::Legacy }
        else if header.len() == 0 || header[header.len() - 1] != 10u8 { HeaderKind::Incomplete }
        else { HeaderKind::Decode }
    ),
{
    if !owner::staged_header_matches(generation_prefix, header) {
        HeaderKind::Legacy
    } else if header.len() == 0 || header[header.len() - 1] != 10u8 {
        HeaderKind::Incomplete
    } else {
        HeaderKind::Decode
    }
}

/// Subtract the header before comparing the record, without adding two u64 lengths.
pub fn generation_record_fits(record: u64, header: u64, limit: u64) -> (fits: bool)
    requires record > 0,
    ensures fits == (record as int + header as int <= limit as int),
{
    if header > limit {
        false
    } else {
        record_fits(record, limit - header)
    }
}

pub fn valid_bounds(max_bytes: u64, max_files: usize) -> (valid: bool)
    ensures valid == (max_bytes > 0 && 1 <= max_files && max_files <= MAX_FILES),
{
    max_bytes > 0 && 1 <= max_files && max_files <= MAX_FILES
}

pub fn record_fits(record_bytes: u64, max_bytes: u64) -> (fits: bool)
    ensures fits == (record_bytes <= max_bytes),
{
    record_bytes <= max_bytes
}

}

pub(crate) mod writing {
    use super::*;
    verus! {
    pub enum WriteRoute { Empty, Reject, Expiring(u64), Plain }

    pub(crate) fn write_route(bytes: u64, limit: u64, keep: Option<u64>) -> (route: WriteRoute)
        ensures route == if bytes == 0 { WriteRoute::Empty }
            else if bytes > limit { WriteRoute::Reject }
            else { match keep { Some(n) => WriteRoute::Expiring(n), None => WriteRoute::Plain } },
    {
        if bytes == 0 { return WriteRoute::Empty; }
        if !record_fits(bytes, limit) { return WriteRoute::Reject; }
        match keep { Some(n) => WriteRoute::Expiring(n), None => WriteRoute::Plain }
    }

    /// Carry the same output handle through a complete write and its flush.
    pub(crate) fn append_record<F, E, W, H>(file: F, bytes: usize, write: W, flush: H)
        -> (out: Result<usize, E>)
        where W: FnOnce(F) -> Result<F, E>, H: FnOnce(F) -> Result<(), E>,
        requires write.requires((file,)),
            forall|f: F| #[trigger] write.ensures((file,), Ok(f)) ==> flush.requires((f,)),
        ensures match out {
            Ok(n) => n == bytes && exists|f: F| #[trigger] write.ensures((file,), Ok(f))
                && flush.ensures((f,), Ok(())),
            Err(e) => write.ensures((file,), Err(e)) ||
                exists|f: F| #[trigger] write.ensures((file,), Ok(f)) && flush.ensures((f,), Err(e)),
        },
    {
        let written = write(file)?;
        flush(written)?;
        Ok(bytes)
    }

    /// Publish only a synced header. The business row goes to the same open file.
    pub(crate) fn publish_generation<F, E, W, S, R, A>(
        opened: Result<F, E>, write: W, sync: S, rename: R, append: A,
    ) -> (out: Result<usize, E>)
        where W: FnOnce(F) -> Result<F, E>, S: FnOnce(&F) -> Result<(), E>,
            R: FnOnce() -> Result<(), E>, A: FnOnce(F) -> Result<usize, E>,
        requires
            forall|file: F| opened == Ok::<F, E>(file) ==> write.requires((file,)),
            forall|file: F, f: F| opened == Ok::<F, E>(file)
                && #[trigger] write.ensures((file,), Ok(f)) ==> sync.requires((&f,)),
            forall|file: F, f: F| opened == Ok::<F, E>(file)
                && #[trigger] write.ensures((file,), Ok(f))
                && sync.ensures((&f,), Ok(())) ==> rename.requires(()),
            forall|file: F, f: F| opened == Ok::<F, E>(file)
                && #[trigger] write.ensures((file,), Ok(f))
                && sync.ensures((&f,), Ok(())) && rename.ensures((), Ok(()))
                ==> append.requires((f,)),
        ensures match opened {
            Err(e) => out == Err::<usize, E>(e),
            Ok(file) => (exists|e: E| #[trigger] write.ensures((file,), Err(e))
                && out == Err::<usize, E>(e))
                || exists|f: F| #[trigger] write.ensures((file,), Ok(f)) && (
                    (exists|e: E| #[trigger] sync.ensures((&f,), Err(e))
                        && out == Err::<usize, E>(e))
                    || (sync.ensures((&f,), Ok(())) && (
                        (exists|e: E| #[trigger] rename.ensures((), Err(e))
                            && out == Err::<usize, E>(e))
                        || (rename.ensures((), Ok(())) && append.ensures((f,), out))))),
        },
    {
        let file = write(opened?)?;
        sync(&file)?;
        rename()?;
        append(file)
    }

    /// Reopen after any required rotation. Preserve the first failed operation.
    pub(crate) fn open_for_append<F, E, L, R, O>(
        present: Result<bool, E>, limit: u64, bytes: u64, length: L, rotate: R, open: O,
    ) -> (out: Result<F, E>)
        where L: FnOnce() -> Result<u64, E>, R: FnOnce() -> Result<(), E>,
            O: FnOnce() -> Result<F, E>,
        requires bytes <= limit,
            present matches Ok(true) ==> length.requires(()),
            forall|n: u64| present matches Ok(true) && #[trigger] length.ensures((), Ok(n))
                && n as int + bytes as int > limit as int ==> rotate.requires(()),
            present matches Ok(false) ==> open.requires(()),
            forall|n: u64| present matches Ok(true) && #[trigger] length.ensures((), Ok(n))
                && (n as int + bytes as int <= limit as int || rotate.ensures((), Ok(())))
                ==> open.requires(()),
        ensures match present {
            Err(e) => out == Err::<F, E>(e),
            Ok(false) => open.ensures((), out),
            Ok(true) => (exists|e: E| #[trigger] length.ensures((), Err(e)) && out == Err::<F, E>(e))
                || exists|n: u64| #[trigger] length.ensures((), Ok(n)) && (
                    if n as int + bytes as int > limit as int {
                        (rotate.ensures((), Ok(())) && open.ensures((), out))
                        || exists|e: E| #[trigger] rotate.ensures((), Err(e)) && out == Err::<F, E>(e)
                    } else { open.ensures((), out) }),
        },
    {
        if present? {
            let n = length()?;
            if needs_rotation(n, limit, bytes) {
                rotate()?;
            }
        }
        open()
    }

    pub enum GenerationAction { Remove, Rotate, Append }

    /// Only a live, adopted generation needs a metadata read.
    pub(crate) fn generation_action<E, F>(
        deadline: Option<u64>, now: u64, limit: u64, bytes: u64, length: F,
    ) -> (out: Result<GenerationAction, E>)
        where F: FnOnce() -> Result<u64, E>,
        requires bytes <= limit, length.requires(()),
        ensures match deadline {
            None => out == Ok::<_, E>(GenerationAction::Rotate),
            Some(end) => if end <= now { out == Ok::<_, E>(GenerationAction::Remove) }
                else { match out {
                    Err(e) => length.ensures((), Err::<u64, E>(e)),
                    Ok(action) => exists|n: u64| #[trigger] length.ensures((), Ok::<u64, E>(n))
                        && action == if n as int + bytes as int > limit as int {
                            GenerationAction::Rotate
                        } else { GenerationAction::Append },
                } },
        },
    {
        let Some(end) = deadline else { return Ok(GenerationAction::Rotate); };
        if owner::generation_expired(end, now) { return Ok(GenerationAction::Remove); }
        let n = length()?;
        if needs_rotation(n, limit, bytes) { Ok(GenerationAction::Rotate) }
        else { Ok(GenerationAction::Append) }
    }

    }
}

verus! {
/// 用减法实现数学整数的完整长度和比较，避免实际 u64 加法溢出。
pub fn needs_rotation(length: u64, max_bytes: u64, record_bytes: u64) -> (rotate: bool)
    requires record_bytes <= max_bytes,
    ensures rotate == (length as int + record_bytes as int > max_bytes as int),
{
    length > max_bytes - record_bytes
}

#[verifier::prophetic]
pub open spec fn regular_result<E, M, I>(
    observed: Result<bool, E>, missing: M, invalid: I, out: Result<bool, E>,
) -> bool
    where M: Fn(&E) -> bool, I: FnOnce() -> E,
{
    match observed {
        Ok(true) => out == Ok::<bool, E>(true),
        Ok(false) => match out {
            Err(error) => invalid.ensures((), error),
            _ => false,
        },
        Err(error) => match out {
            Ok(false) => missing.ensures((&error,), true),
            Err(original) => original == error && missing.ensures((&error,), false),
            _ => false,
        },
    }
}

/// metadata 的类型观察由标准接口提供；分类及原错误的移交归本所有者。
pub fn regular_member<E, M, I>(observed: Result<bool, E>, missing: M, invalid: I)
    -> (out: Result<bool, E>)
    where M: Fn(&E) -> bool, I: FnOnce() -> E,
    requires forall|error: &E| missing.requires((error,)), invalid.requires(()),
    ensures regular_result(observed, missing, invalid, out),
{
    match observed {
        Ok(true) => Ok(true),
        Ok(false) => Err(invalid()),
        Err(error) => if missing(&error) { Ok(false) } else { Err(error) },
    }
}

/// 状态轨迹只用于证明；运行时不收集、克隆或缓存成员观察。
pub open spec fn phase_prefix<S, E>(
    states: Seq<S>, initial: S, first: int,
    step: spec_fn(S, usize, (S, Result<(), E>)) -> bool,
) -> bool {
    states.len() > 0 && states.first() == initial
        && forall|i: int| 0 <= i < states.len() - 1 ==>
            #[trigger] step(states[i], (first + i) as usize,
                (states[i + 1], Ok::<(), E>(())))
}

pub open spec fn phase_result<S, E>(
    initial: S, first: usize, end: usize,
    step: spec_fn(S, usize, (S, Result<(), E>)) -> bool,
    out: (S, Result<(), E>),
) -> bool {
    exists|states: Seq<S>| phase_prefix(states, initial, first as int, step)
        && match out.1 {
            Ok(()) => states.len() == end as int - first as int + 1
                && out.0 == states.last(),
            Err(error) => first as int + states.len() - 1 < end as int
                && step(states.last(), (first as int + states.len() - 1) as usize,
                    (out.0, Err::<(), E>(error))),
        }
}

/// 按原顺序调用每个槽位；返回当前失败的完整状态和错误，不执行后续槽位。
fn run_phase<S, E, F>(
    initial: S, first: usize, end: usize, operation: F,
) -> (out: (S, Result<(), E>))
    where F: Fn(S, usize) -> (S, Result<(), E>),
    requires first <= end,
        forall|state: S, index: usize| first <= index < end ==>
            #[trigger] operation.requires((state, index)),
    ensures forall|step: spec_fn(S, usize, (S, Result<(), E>)) -> bool|
        (forall|state: S, index: usize, observed: (S, Result<(), E>)|
            first <= index < end && #[trigger] operation.ensures((state, index), observed)
                ==> step(state, index, observed))
        ==> #[trigger] phase_result(initial, first, end, step, out),
{
    let ghost step = |state: S, index: usize, observed: (S, Result<(), E>)|
        operation.ensures((state, index), observed);
    let mut state = initial;
    let mut index = first;
    let ghost states = seq![initial];
    while index < end
        invariant first <= index <= end,
            states.len() == index as int - first as int + 1,
            states.last() == state,
            phase_prefix(states, initial, first as int, step),
            forall|s: S, i: usize, result: (S, Result<(), E>)| #[trigger] step(s, i, result)
                == operation.ensures((s, i), result),
            forall|state: S, index: usize| first <= index < end ==>
                #[trigger] operation.requires((state, index)),
        decreases end - index,
    {
        let ghost before = state;
        let observed = operation(state, index);
        let ghost original = observed;
        let (after, result) = observed;
        assert(operation.ensures((before, index), original));
        assert(step(before, index, original));
        match result {
            Err(error) => {
                let out = (after, Err(error));
                assert forall|relation: spec_fn(S, usize, (S, Result<(), E>)) -> bool|
                    (forall|s: S, i: usize, result: (S, Result<(), E>)|
                        first <= i < end && #[trigger] operation.ensures((s, i), result)
                            ==> relation(s, i, result))
                    implies #[trigger] phase_result(initial, first, end, relation, out) by {
                    assert forall|j: int| 0 <= j < states.len() - 1 implies
                        #[trigger] relation(states[j], (first as int + j) as usize,
                            (states[j + 1], Ok::<(), E>(()))) by {
                        assert(step(states[j], (first as int + j) as usize,
                            (states[j + 1], Ok::<(), E>(()))));
                    }
                    assert(phase_prefix(states, initial, first as int, relation));
                }
                return out;
            },
            Ok(_success) => {
                assert(_success == ());
                assert(original == (after, Ok::<(), E>(_success)));
            },
        }
        assert(original == (after, Ok::<(), E>(())));
        proof {
            let previous = states;
            states = states.push(after);
            assert forall|i: int| 0 <= i < states.len() - 1 implies
                #[trigger] step(states[i], (first as int + i) as usize,
                    (states[i + 1], Ok::<(), E>(()))) by {
                if i < previous.len() - 1 {
                    assert(step(previous[i], (first as int + i) as usize,
                        (previous[i + 1], Ok::<(), E>(()))) );
                } else {
                    assert(i == previous.len() - 1);
                    assert(states[i] == before);
                    assert(states[i + 1] == after);
                    assert((first as int + i) as usize == index);
                    assert(step(before, index, (after, Ok::<(), E>(()))) );
                }
            }
        }
        state = after;
        index += 1;
    }
    let out = (state, Ok(()));
    assert forall|relation: spec_fn(S, usize, (S, Result<(), E>)) -> bool|
        (forall|s: S, i: usize, result: (S, Result<(), E>)|
            first <= i < end && #[trigger] operation.ensures((s, i), result)
                ==> relation(s, i, result))
        implies #[trigger] phase_result(initial, first, end, relation, out) by {
        assert forall|j: int| 0 <= j < states.len() - 1 implies
            #[trigger] relation(states[j], (first as int + j) as usize,
                (states[j + 1], Ok::<(), E>(()))) by {
            assert(step(states[j], (first as int + j) as usize,
                (states[j + 1], Ok::<(), E>(()))));
        }
        assert(phase_prefix(states, initial, first as int, relation));
    }
    out
}

#[verifier::prophetic]
pub open spec fn check_result<S, E, C>(
    state: S, index: usize, check: C, out: (S, Result<(), E>),
) -> bool
    where C: Fn(S, usize) -> (S, Result<bool, E>),
{
    match out.1 {
        Ok(()) => check.ensures((state, index), (out.0, Ok::<bool, E>(true)))
            || check.ensures((state, index), (out.0, Ok::<bool, E>(false))),
        Err(error) => check.ensures((state, index), (out.0, Err::<bool, E>(error))),
    }
}

fn check_slot<S, E, C>(state: S, index: usize, check: &C)
    -> (out: (S, Result<(), E>))
    where C: Fn(S, usize) -> (S, Result<bool, E>),
    requires check.requires((state, index)),
    ensures check_result(state, index, *check, out),
{
    let ghost initial = state;
    let (state, observed) = (*check)(state, index);
    let ghost original = observed;
    let ghost after = state;
    let out = match observed {
        Ok(_present) => {
            assert((*check).ensures((initial, index), (after, Ok::<bool, E>(_present))));
            let out = (state, Ok(()));
            assert(check_result(initial, index, *check, out));
            out
        },
        Err(error) => {
            assert((*check).ensures((initial, index), (after, Err::<bool, E>(error))));
            let out = (state, Err(error));
            assert(check_result(initial, index, *check, out));
            out
        },
    };
    assert(check.ensures((initial, index), (after, original)));
    out
}

#[verifier::prophetic]
pub open spec fn remove_result<S, E, C, D>(
    initial: S, index: usize, check: C, remove: D, out: (S, Result<(), E>),
) -> bool
    where C: Fn(S, usize) -> (S, Result<bool, E>),
          D: Fn(S, usize) -> (S, Result<(), E>),
{
    exists|state: S, observed: Result<bool, E>|
        #[trigger] check.ensures((initial, index), (state, observed)) && match observed {
            Err(error) => out == (state, Err::<(), E>(error)),
            Ok(false) => out == (state, Ok::<(), E>(())),
            Ok(true) => remove.ensures((state, index), out),
        }
}

fn remove_member<S, E, C, D>(state: S, index: usize, check: &C, remove: &D)
    -> (out: (S, Result<(), E>))
    where C: Fn(S, usize) -> (S, Result<bool, E>),
          D: Fn(S, usize) -> (S, Result<(), E>),
    requires check.requires((state, index)),
        forall|state: S| remove.requires((state, index)),
    ensures remove_result(state, index, *check, *remove, out),
{
    let ghost initial = state;
    let (state, observed) = check(state, index);
    let ghost original = observed;
    let ghost after_check = state;
    let out = match observed {
        Err(error) => (state, Err(error)),
        Ok(false) => (state, Ok(())),
        Ok(true) => remove(state, index),
    };
    assert(check.ensures((initial, index), (after_check, original)));
    out
}

#[verifier::prophetic]
pub open spec fn move_result<S, E, C, R>(
    initial: S, target: usize, check: C, rename: R, out: (S, Result<(), E>),
) -> bool
    where C: Fn(S, usize) -> (S, Result<bool, E>),
          R: Fn(S, usize, usize) -> (S, Result<(), E>),
{
    exists|state: S, observed: Result<bool, E>|
        #[trigger] check.ensures((initial, (target - 1) as usize), (state, observed)) && match observed {
            Err(error) => out == (state, Err::<(), E>(error)),
            Ok(false) => out == (state, Ok::<(), E>(())),
            Ok(true) => rename.ensures((state, (target - 1) as usize, target), out),
        }
}

fn move_member<S, E, C, R>(state: S, target: usize, check: &C, rename: &R)
    -> (out: (S, Result<(), E>))
    where C: Fn(S, usize) -> (S, Result<bool, E>),
          R: Fn(S, usize, usize) -> (S, Result<(), E>),
    requires target > 0, check.requires((state, (target - 1) as usize)),
        forall|state: S| #[trigger] rename.requires((state, (target - 1) as usize, target)),
    ensures move_result(state, target, *check, *rename, out),
{
    let ghost initial = state;
    let (state, observed) = check(state, target - 1);
    let ghost original = observed;
    let ghost after_check = state;
    let out = match observed {
        Err(error) => (state, Err(error)),
        Ok(false) => (state, Ok(())),
        Ok(true) => rename(state, target - 1, target),
    };
    assert(check.ensures((initial, (target - 1) as usize), (after_check, original)));
    out
}

#[verifier::prophetic]
pub open spec fn checked_phase<S, E, C>(
    initial: S, count: usize, check: C, out: (S, Result<(), E>),
) -> bool
    where C: Fn(S, usize) -> (S, Result<bool, E>),
{
    phase_result(initial, 0, count,
        |state: S, index: usize, observed: (S, Result<(), E>)|
            check_result(state, index, check, observed), out)
}

fn validate_members<S, E, C>(state: S, count: usize, check: &C)
    -> (out: (S, Result<(), E>))
    where C: Fn(S, usize) -> (S, Result<bool, E>),
    requires forall|state: S, index: usize| check.requires((state, index)),
    ensures checked_phase(state, count, *check, out),
{
    let operation = |state: S, index: usize| -> (out: (S, Result<(), E>))
        ensures check_result(state, index, *check, out),
    { check_slot(state, index, check) };
    let out = run_phase(state, 0, count, operation);
    out
}

#[verifier::prophetic]
pub open spec fn adoption_result<S, E, C, D>(
    initial: S, count: usize, check: C, remove: D, out: (S, Result<(), E>),
) -> bool
    where C: Fn(S, usize) -> (S, Result<bool, E>),
          D: Fn(S, usize) -> (S, Result<(), E>),
{
    exists|state: S, observed: Result<(), E>| #[trigger] checked_phase(initial, MAX_FILES, check, (state, observed))
        && match observed {
            Err(error) => out == (state, Err::<(), E>(error)),
            Ok(()) => phase_result(state, count, MAX_FILES,
                |before: S, index: usize, result: (S, Result<(), E>)|
                    remove_result(before, index, check, remove, result), out),
        }
}

/// 所有保留槽位先检查完毕，随后才依次重查和删除超出当前政策的成员。
pub fn adopt_members<S, E, C, D>(state: S, count: usize, check: C, remove: D)
    -> (out: (S, Result<(), E>))
    where C: Fn(S, usize) -> (S, Result<bool, E>),
          D: Fn(S, usize) -> (S, Result<(), E>),
    requires 1 <= count <= MAX_FILES,
        forall|state: S, index: usize| check.requires((state, index)),
        forall|state: S, index: usize| remove.requires((state, index)),
    ensures adoption_result(state, count, check, remove, out),
{
    let ghost initial = state;
    let (state, observed) = validate_members(state, MAX_FILES, &check);
    let ghost after_check = state;
    let ghost original = observed;
    let out = match observed {
        Err(error) => (state, Err(error)),
        Ok(()) => {
            let check_ref = &check;
            let remove_ref = &remove;
            let operation = |state: S, index: usize| -> (out: (S, Result<(), E>))
                ensures remove_result(state, index, *check_ref, *remove_ref, out),
            { remove_member(state, index, check_ref, remove_ref) };
            let out = run_phase(state, count, MAX_FILES, operation);
            out
        },
    };
    assert(checked_phase(initial, MAX_FILES, check, (after_check, original)));
    out
}

#[verifier::prophetic]
pub open spec fn rotation_result<S, E, C, D, R>(
    initial: S, count: usize, check: C, remove: D, rename: R, out: (S, Result<(), E>),
) -> bool
    where C: Fn(S, usize) -> (S, Result<bool, E>),
          D: Fn(S, usize) -> (S, Result<(), E>),
          R: Fn(S, usize, usize) -> (S, Result<(), E>),
{
    exists|state: S, observed: Result<(), E>| #[trigger] checked_phase(initial, count, check, (state, observed))
        && match observed {
            Err(error) => out == (state, Err::<(), E>(error)),
            Ok(()) => exists|after: S, removed: Result<(), E>|
                #[trigger] remove_result(state, (count - 1) as usize, check, remove, (after, removed))
                && match removed {
                    Err(error) => out == (after, Err::<(), E>(error)),
                    Ok(()) => phase_result(after, 0, (count - 1) as usize,
                        |before: S, offset: usize, result: (S, Result<(), E>)|
                            move_result(before, (count - 1 - offset) as usize, check, rename, result), out),
                },
        }
}

/// 全部成员检查通过后才删除最旧成员；再按降序重查来源并搬移，保留首错。
pub fn rotate_members<S, E, C, D, R>(state: S, count: usize, check: C, remove: D, rename: R)
    -> (out: (S, Result<(), E>))
    where C: Fn(S, usize) -> (S, Result<bool, E>),
          D: Fn(S, usize) -> (S, Result<(), E>),
          R: Fn(S, usize, usize) -> (S, Result<(), E>),
    requires 1 <= count <= MAX_FILES,
        forall|state: S, index: usize| check.requires((state, index)),
        forall|state: S, index: usize| remove.requires((state, index)),
        forall|state: S, source: usize, target: usize| rename.requires((state, source, target)),
    ensures rotation_result(state, count, check, remove, rename, out),
{
    let ghost initial = state;
    let (state, observed) = validate_members(state, count, &check);
    let ghost after_check = state;
    let ghost original = observed;
    let out = match observed {
        Err(error) => (state, Err(error)),
        Ok(()) => {
            let (state, observed) = remove_member(state, count - 1, &check, &remove);
            let ghost after_remove = state;
            let ghost removed = observed;
            let out = match observed {
                Err(error) => (state, Err(error)),
                Ok(()) => {
                    let check_ref = &check;
                    let rename_ref = &rename;
                    let operation = |state: S, offset: usize| -> (out: (S, Result<(), E>))
                        requires offset < count - 1,
                        ensures move_result(state, (count - 1 - offset) as usize, *check_ref, *rename_ref, out),
                    { move_member(state, count - 1 - offset, check_ref, rename_ref) };
                    let out = run_phase(state, 0, count - 1, operation);
                    out
                },
            };
            assert(remove_result(after_check, (count - 1) as usize, check, remove,
                (after_remove, removed)));
            out
        },
    };
    assert(checked_phase(initial, count, check, (after_check, original)));
    out
}

}
