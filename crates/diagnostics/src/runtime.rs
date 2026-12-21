//! Explicit host adoption of runtime logging; absent adoption preserves the caller's sink.
#[cfg(not(verus_keep_ghost))]
use crate::verus;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

verus! {
/// argv[0] is the executable and has no user argument index.
pub(crate) fn argument_index(argv: usize) -> (index: Option<usize>)
    ensures index.is_none() == (argv == 0),
        index matches Some(i) ==> i as int + 1 == argv,
{
    argv.checked_sub(1)
}

pub fn retention_window_valid(window: Option<u64>) -> (valid: bool)
    ensures valid == (window != Some(0u64)),
{
    match window {
        None => true,
        Some(seconds) => seconds > 0,
    }
}

#[cfg_attr(not(verus_keep_ghost), derive(serde::Deserialize))]
#[cfg_attr(not(verus_keep_ghost), serde(rename_all = "snake_case"))]
enum Event<T, A> {
    Diagnostic(String),
    #[cfg_attr(not(verus_keep_ghost), serde(rename = "event"))]
    Trace(T),
    InvalidArgument(A),
    ExitCode(u8),
}

/// A decoded exit ends the session. Continue only after successful dispatch.
fn command_step<T, A, E, F, D, R, I>(
    next: Option<Result<Event<T, A>, E>>, eof: F, diagnostic: D, receive: R, invalid: I,
) -> (out: Result<Option<u8>, E>)
    where F: FnOnce() -> E, D: FnOnce(String), R: FnOnce(T) -> Result<(), E>,
        I: FnOnce(A) -> Result<(), E>,
    requires eof.requires(()),
        forall|m:String| diagnostic.requires((m,)),
        forall|t:T| receive.requires((t,)),
        forall|a:A| invalid.requires((a,)),
    ensures match next {
        None => out matches Err(e) && eof.ensures((), e),
        Some(Err(e)) => out == Err::<Option<u8>, E>(e),
        Some(Ok(Event::ExitCode(code))) => out == Ok::<_, E>(Some(code)),
        Some(Ok(Event::Diagnostic(m))) => out == Ok::<_, E>(None) && diagnostic.ensures((m,), ()),
        Some(Ok(Event::Trace(t))) => match out {
            Ok(stop) => stop.is_none() && receive.ensures((t,), Ok(())),
            Err(e) => receive.ensures((t,), Err(e)),
        },
        Some(Ok(Event::InvalidArgument(a))) => match out {
            Ok(stop) => stop.is_none() && invalid.ensures((a,), Ok(())),
            Err(e) => invalid.ensures((a,), Err(e)),
        },
    },
{
    let Some(event) = next else { return Err(eof()); };
    match event? {
        Event::Diagnostic(message) => diagnostic(message),
        Event::Trace(event) => receive(event)?,
        Event::InvalidArgument(argument) => invalid(argument)?,
        Event::ExitCode(code) => return Ok(Some(code)),
    }
    Ok(None)
}

fn after_publication<E, F>(first: Result<(), E>, mirror: F) -> (out: Result<(), E>)
    where F: FnOnce() -> Result<(), E>,
    requires first.is_ok() ==> mirror.requires(()),
    ensures match first {
        Err(e) => out == Err::<(), E>(e),
        Ok(()) => mirror.ensures((), out),
    },
{
    first?;
    mirror()
}
}
#[cfg(not(verus_keep_ghost))]
use crate::{
    error::{Failure, NativeIoError},
    logging::{self, Level, Logger},
    rolling::{ExpiredLogs, RollingFile},
    verified_runtime,
};
#[cfg(not(verus_keep_ghost))]
use serde::Deserialize;
#[cfg(not(verus_keep_ghost))]
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

#[cfg(not(verus_keep_ghost))]
pub const CONFIG_PATH: &str = ".chrono-harness/logging.json";

/// Record an existing CLI diagnostic without inventing a typed domain cause from its text.
/// The command still publishes its original diagnostic through its existing output boundary.
#[cfg(not(verus_keep_ghost))]
// verus-boundary 67fab7750bf002bffbb17ad5301f4c8a3d118adb4f2bb4a75a8f54a98b83a77f Publishes the command diagnostic through the tracing dispatcher.
pub fn diagnostic(message: &str) {
    tracing::error!(event_id = "cli.diagnostic", message = message);
}

#[cfg(not(verus_keep_ghost))]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub schema: String,
    pub level: String,
    pub directory: String,
    pub max_bytes: u64,
    pub max_files: usize,
    pub keep_seconds: Option<u64>,
    pub stderr: bool,
}

#[cfg(not(verus_keep_ghost))]
impl Policy {
    // verus-boundary 63c69223cd8cc196e3a7b9c0d26cdb4e40251fcc34ee5ec5623020adbf55ee16 Maps policy_level results to tracing Level constants or a structured config error.
    fn level(&self) -> Result<Level, Failure> {
        use verified_runtime::LogLevel;
        match verified_runtime::policy_level(&self.level) {
            Some(LogLevel::Trace) => Ok(Level::TRACE),
            Some(LogLevel::Debug) => Ok(Level::DEBUG),
            Some(LogLevel::Info) => Ok(Level::INFO),
            Some(LogLevel::Warn) => Ok(Level::WARN),
            Some(LogLevel::Error) => Ok(Level::ERROR),
            None => Err(Failure::new("E_LOG_CONFIG", "unknown runtime log level")),
        }
    }

    // verus-boundary c78854f9a7ca04e33dcec84d69637150e76de2607b36ba339062844579375577 Decodes native Path components for policy_directory_allowed and supplies policy_fields_allowed and level with the parsed configuration.
    fn validate(&self) -> Result<(), Failure> {
        let directory = Path::new(&self.directory);
        let allowed = verified_runtime::policy_directory_allowed(
            &self.directory,
            directory.components().count(),
            directory
                .components()
                .all(|c| matches!(c, Component::Normal(_))),
            directory.components().collect::<PathBuf>().to_str()
                == Some(self.directory.trim_end_matches('/')),
        );
        if !verified_runtime::policy_fields_allowed(
            &self.schema,
            allowed,
            crate::verified_rolling::valid_bounds(self.max_bytes, self.max_files),
            self.max_bytes,
            crate::rolling::MAX_RUNTIME_LOG_BYTES,
            self.keep_seconds,
        ) {
            return Err(Failure::new(
                "E_LOG_CONFIG",
                "invalid runtime logging schema, directory or finite bounds",
            ));
        }
        self.level()?;
        Ok(())
    }
}

#[cfg(not(verus_keep_ghost))]
pub struct RuntimeSink<W> {
    file: RollingFile,
    stderr: Option<W>,
}

#[cfg(not(verus_keep_ghost))]
impl<W: Write> Write for RuntimeSink<W> {
    // verus-boundary 1c7fd13a74d465b52a11d514bc402047d804b25cc2fa3efb8ed4df2af13b9436 Supplies actual file and stderr writes to write_mirrors and preserves both IO errors.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let (_, _, result) = verified_runtime::write_mirrors(
            &mut self.file,
            self.stderr.as_mut(),
            bytes.len(),
            |file| {
                let result = file.write_all(bytes);
                (file, result)
            },
            |stderr| {
                verified_runtime::write_and_flush(
                    stderr,
                    |stderr| {
                        let result = stderr.write_all(bytes);
                        (stderr, result)
                    },
                    |stderr| {
                        let result = stderr.flush();
                        (stderr, result)
                    },
                )
            },
            |file, stderr| {
                io::Error::other(io_failure(file).with_related("stderr", io_failure(stderr)))
            },
        );
        result
    }

    // verus-boundary 56becb00b17aa21be15cfe35f3132a61b50f72e3b26569980c78f66d51354960 Passes the native file and optional stderr flush operations to flush_mirrors.
    fn flush(&mut self) -> io::Result<()> {
        let (_, _, result) = verified_runtime::flush_mirrors(
            &mut self.file,
            self.stderr.as_mut(),
            |file| {
                let result = file.flush();
                (file, result)
            },
            |stderr| {
                let result = stderr.flush();
                (stderr, result)
            },
        );
        result
    }
}

#[cfg(not(verus_keep_ghost))]
// verus-boundary 824813a2816ffb670bc89270a63a8afd4b3bc6f9e4b9202802226f8900337492 Converts the OS error into the native Failure wrapper without replacing its cause.
fn io_failure(error: io::Error) -> Failure {
    Failure::wrap(
        "E_RUNTIME_LOG",
        "runtime logging IO failed",
        NativeIoError::new(error),
    )
}

#[cfg(not(verus_keep_ghost))]
// verus-boundary 9d94633c5af97c36d4dc43c26f45dc379025746a53353b734ed795dde9326891 Feeds symlink metadata and bounded reads to regular_member and policy_size_allowed and deserializes the adopted JSON.
fn load_policy(root: &Path) -> Result<Option<Policy>, Failure> {
    let config = root.join(CONFIG_PATH);
    let present = crate::verified_rolling::regular_member(
        fs::symlink_metadata(&config)
            .map(|metadata| metadata.is_file())
            .map_err(Some),
        |error: &Option<io::Error>| {
            error
                .as_ref()
                .is_some_and(|error| error.kind() == io::ErrorKind::NotFound)
        },
        || None,
    );
    match present {
        Ok(false) => return Ok(None),
        Ok(true) => (),
        Err(None) => {
            return Err(Failure::new(
                "E_LOG_CONFIG",
                "runtime log policy must be a regular file",
            ));
        }
        Err(Some(error)) => return Err(io_failure(error)),
    }
    let mut bytes = Vec::new();
    File::open(&config)
        .map_err(io_failure)?
        .take((verified_runtime::POLICY_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(io_failure)?;
    if !verified_runtime::policy_size_allowed(bytes.len()) {
        return Err(Failure::new(
            "E_LOG_CONFIG",
            "runtime log policy exceeds 16384 bytes",
        ));
    }
    let policy: Policy = serde_json::from_slice(&bytes).map_err(|source| {
        Failure::wrap(
            "E_LOG_CONFIG",
            "invalid runtime log policy",
            logging::LogFailure::Json {
                source,
                observed_fields: Default::default(),
            },
        )
    })?;
    policy.validate()?;
    Ok(Some(policy))
}

#[cfg(not(verus_keep_ghost))]
// verus-boundary 610ec5cfa8605cd3976350221ca5ac9547cba290f90a86589feb81533b10bbda Canonicalizes the path, opens RollingFile and supplies the caller's writer when mirror_enabled selects it.
fn sink<W>(
    root: &Path,
    policy: &Policy,
    stderr: W,
    explicit: bool,
) -> Result<RuntimeSink<W>, Failure> {
    let root = fs::canonicalize(root).map_err(io_failure)?;
    let file = RollingFile::open_with_window(
        &root.join(&policy.directory),
        policy.max_bytes,
        policy.max_files,
        policy.keep_seconds,
    )
    .map_err(io_failure)?;
    Ok(RuntimeSink {
        file,
        stderr: verified_runtime::mirror_enabled(policy.stderr, explicit).then_some(stderr),
    })
}

/// Retire adopted log generations even when all log writers are idle.
#[cfg(not(verus_keep_ghost))]
// verus-boundary bfb531e179dea20ef7d12cbdc04f6370050c13acd28ad0a8b406d159d991198c Loads the on-disk policy and invokes filesystem expiry with the maintenance_policy result.
pub fn maintain_at(root: &Path, observed: u64) -> Result<Option<ExpiredLogs>, Failure> {
    let policy = load_policy(root)?.map(|policy| {
        let keep_seconds = policy.keep_seconds;
        (policy, keep_seconds)
    });
    let Some((policy, keep_seconds)) = verified_runtime::maintenance_policy(policy) else {
        return Ok(None);
    };
    let root = fs::canonicalize(root).map_err(io_failure)?;
    RollingFile::expire(&root.join(&policy.directory), observed, keep_seconds)
        .map(Some)
        .map_err(io_failure)
}

#[cfg(not(verus_keep_ghost))]
// verus-boundary 6ae2252bccc175d4ee5876f04b13564fb61cae0bbcd9e6a8b0e82985f0d8d4f1 Reads OS time for the selected host's retention pass.
pub fn maintain(root: &Path) -> Result<Option<ExpiredLogs>, Failure> {
    maintain_at(root, crate::rolling::unix_seconds().map_err(io_failure)?)
}

#[cfg(not(verus_keep_ghost))]
// verus-boundary 7297d8f7e6512a0730f3c44bb5d76176fe5778648a8a2ad9d48c050ef1c55c97 Passes the host file and stderr writer to use_policy and opens a tracing subscriber for adoption.
pub fn configured_logger<W: Write + Send + 'static>(
    root: &Path,
    producer: &str,
    stderr: W,
) -> Result<Option<Logger<RuntimeSink<W>>>, Failure> {
    verified_runtime::use_policy(
        load_policy(root),
        stderr,
        |policy, stderr| {
            Ok(Some(Logger::new(
                producer,
                policy.level()?,
                sink(root, &policy, stderr, false)?,
            )))
        },
        |_| Ok(None),
    )
}

/// Preserve a library caller's chosen sink and level when the host has not adopted file logs.
#[cfg(not(verus_keep_ghost))]
// verus-boundary 736da91da4cdd8410d3d472b97c6ea4d079d4dffb289b51c1bc1bb41c939e482 Binds the caller's native sink and default tracing level to the callbacks selected by use_policy.
pub fn logger<W: Write + Send + 'static>(
    root: &Path,
    producer: &str,
    default_level: Level,
    stderr: W,
) -> Result<Logger<Box<dyn Write + Send>>, Failure> {
    verified_runtime::use_policy(
        load_policy(root),
        stderr,
        |policy, stderr| {
            Ok(Logger::new(
                producer,
                policy.level()?,
                Box::new(sink(root, &policy, stderr, true)?) as Box<dyn Write + Send>,
            ))
        },
        |stderr| {
            Ok(Logger::new(
                producer,
                default_level,
                Box::new(stderr) as Box<dyn Write + Send>,
            ))
        },
    )
}

#[cfg(not(verus_keep_ghost))]
// verus-boundary 027798dfb9750c95ac827a83de77be1bca03a2038606cde173d0af82f8cd3593 Attempts stderr publication of the original runtime Failure when ordinary logging is unavailable.
fn emergency(producer: &str, failure: &Failure) {
    let logger = Logger::stderr(producer);
    let _ = logger.run(|| {
        logging::failure(
            "runtime.logging_failed",
            &failure.to_string(),
            &failure.record(),
        )
    });
    let _ = logger.finish();
    // An unavailable emergency stderr cannot be advertised as persisted evidence.
}

/// Main-boundary adapter. Explicit --host-root wins; otherwise use the actual cwd.
/// No parent-directory search, environment activation, background task or global subscriber.
#[cfg(not(verus_keep_ghost))]
// verus-boundary 56d720af58d64df025c67f39793ae1bcb6d6248b2cf2bd41d0d7de976bb09a41 Supplies OS arguments to host_root_index and reads the working directory only without a complete host pair.
pub fn cli(producer: &str, work: impl FnOnce() -> u8) -> u8 {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let root = verified_runtime::host_root_index(&args, |arg| arg == "--host-root")
        .map(|pos| PathBuf::from(&args[pos]))
        .map(Ok)
        .unwrap_or_else(std::env::current_dir);
    let root = match root {
        Ok(root) => root,
        Err(error) => {
            emergency(producer, &io_failure(error));
            return 2;
        }
    };
    let operation = args.first().and_then(|arg| arg.to_str()).unwrap_or("");
    cli_at(&root, producer, operation, work)
}

/// Use a host and operation already selected by an entry with positional arguments.
#[cfg(not(verus_keep_ghost))]
// verus-boundary e23f682b421d09882f59299f2daa608ee9a03a2c93054ef3dde3dd96c0ad8081 Supplies the real process ID and caller callback to the tracing session.
pub fn cli_at(root: &Path, producer: &str, operation: &str, work: impl FnOnce() -> u8) -> u8 {
    cli_session(root, producer, operation, std::process::id(), || Ok(work()))
}

/// Record the lifecycle reported by an independently installed command.
#[cfg(not(verus_keep_ghost))]
// verus-boundary 4f31d325a7ee390af9c6d79643fe5ae6d656ca168d46052440b9d74a49a741d8 Serde iterates the input until command_step stops. Native tracing supplies receive and publication outcomes to command_step, after_publication and write_and_flush.
pub fn cli_events(
    root: &Path,
    producer: &str,
    operation: &str,
    pid: u32,
    input: impl Read,
    ready: impl Write,
) -> u8 {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct InvalidArgument {
        argv_index: usize,
        bytes: Vec<u8>,
    }
    cli_session(root, producer, operation, pid, || {
        let (_, result) = verified_runtime::write_and_flush(
            ready,
            |mut ready| {
                let result = ready.write_all(b"{\"ready\":true}\n");
                (ready, result)
            },
            |mut ready| {
                let result = ready.flush();
                (ready, result)
            },
        );
        result.map_err(io_failure)?;
        let mut receiver = crate::trace_events::receiver();
        let mut events = serde_json::Deserializer::from_reader(input)
            .into_iter::<Event<tracing_tunnel::TracingEvent, InvalidArgument>>();
        loop {
            let next = events.next().map(|item| {
                item.map_err(|error| Failure::wrap("E_LOG_PROTOCOL", error.to_string(), error))
            });
            if let Some(code) = command_step(
                next,
                || {
                    Failure::new(
                        "E_LOG_PROTOCOL",
                        "command ended without reporting its exit code",
                    )
                },
                |message| diagnostic(&message),
                |event| {
                    receiver
                        .try_receive(event)
                        .map_err(|error| Failure::wrap("E_LOG_PROTOCOL", error.to_string(), error))
                },
                |argument| {
                    let error = Failure::new("E_USAGE", "arguments must be valid UTF-8.")
                        .at("argv_index", argument.argv_index as u64)
                        .at(
                            "argument_index",
                            serde_json::json!(argument_index(argument.argv_index)),
                        )
                        .at("argument_bytes", serde_json::json!(argument.bytes));
                    let publish = || {
                        logging::failure(
                            "cli.invalid_argument",
                            &error.to_string(),
                            &error.record(),
                        )
                    };
                    let failed =
                        |e: serde_json::Error| Failure::new("E_RUNTIME_LOG", e.to_string());
                    after_publication(publish().map_err(failed), || {
                        let (_, result) = verified_runtime::write_and_flush(
                            Logger::stderr(producer),
                            |stderr| {
                                let sent = stderr.run(publish).map_err(failed);
                                (stderr, sent)
                            },
                            |stderr| {
                                let finished = stderr.finish().map_err(|_| {
                                    Failure::new(
                                        "E_RUNTIME_LOG",
                                        "cannot publish invalid argument to stderr",
                                    )
                                });
                                (stderr, finished)
                            },
                        );
                        result
                    })
                },
            )? {
                return Ok(code);
            }
        }
    })
}

#[cfg(not(verus_keep_ghost))]
// verus-boundary a639bcfb33c2b539db91c417ed09b8b80f8040018a8e71d453cbe15c64831c32 Supplies the configured logger to use_policy and wraps work in native tracing, rendering session_exit failures to the emergency sink.
fn cli_session(
    root: &Path,
    producer: &str,
    operation: &str,
    pid: u32,
    work: impl FnOnce() -> Result<u8, Failure>,
) -> u8 {
    let failed = |error: Failure| {
        emergency(producer, &error);
        2
    };
    verified_runtime::use_policy(
        configured_logger(root, producer, io::stderr()),
        work,
        |logger, work| {
            let exit = logger.run(|| {
                let span = tracing::info_span!("cli", pid, operation, host_root = %root.display());
                let _entered = span.enter();
                tracing::info!(event_id = "cli.started", "command started");
                let exit = work()?;
                if exit == 0 {
                    tracing::info!(
                        event_id = "cli.finished",
                        exit_code = exit,
                        "command returned"
                    );
                } else {
                    tracing::error!(
                        event_id = "cli.finished",
                        exit_code = exit,
                        "command returned with failure"
                    );
                }
                Ok(exit)
            });
            Ok(verified_runtime::session_exit(
                exit,
                logger.finish(),
                |outcome| {
                    let failure = match outcome {
                        verified_runtime::SessionFailure::Protocol(error) => error,
                        verified_runtime::SessionFailure::Finish { operation, errors } => {
                            let failure =
                                Failure::new("E_RUNTIME_LOG", "runtime log publication failed");
                            let cause = match operation {
                                Ok(code) => failure.at("operation_exit_code", u64::from(code)),
                                Err(source) => failure.with_related("protocol", source),
                            };
                            let mut failure = cause;
                            for error in errors {
                                failure = failure.with_related("logging", error);
                            }
                            failure
                        }
                    };
                    emergency(producer, &failure);
                },
            ))
        },
        |work| work(),
    )
    .unwrap_or_else(failed)
}
