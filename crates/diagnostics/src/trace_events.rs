//! Replay an installed producer's tracing stream through the host's runtime logger.
//! The explicit writer is acknowledged by its owner so its original failure reaches Logger.
#[cfg(not(verus_keep_ghost))]
use crate::verus;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

verus! {
/// A failed read wins even if no bytes arrived. Only a nonempty line is decoded.
pub(crate) fn decode_line<T, E, F, D>(read: Result<usize, E>, eof: F, decode: D)
    -> (out: Result<T, E>)
    where F: FnOnce() -> E, D: FnOnce() -> Result<T, E>,
    requires
        read == Ok::<usize, E>(0) ==> eof.requires(()),
        (read matches Ok(n) && n > 0) ==> decode.requires(()),
    ensures match read {
        Err(e) => out == Err::<T, E>(e),
        Ok(n) => if n == 0 { out matches Err(e) && eof.ensures((), e) }
            else { decode.ensures((), out) },
    },
{
    if read? == 0 { return Err(eof()); }
    decode()
}

#[cfg_attr(not(verus_keep_ghost), derive(serde::Deserialize))]
#[cfg_attr(not(verus_keep_ghost), serde(rename_all = "snake_case"))]
pub(crate) enum Request<T> {
    Event(T),
    Finish,
}

/// Continue only after a delivered event and a successful acceptance reply.
pub(crate) fn replay_step<T, E, R, A>(request: Result<Request<T>, E>, receive: R, accept: A)
    -> (out: Result<bool, E>)
    where R: FnOnce(T) -> Result<(), E>, A: FnOnce() -> Result<(), E>,
    requires
        forall|event:T| request == Ok::<_, E>(Request::Event(event))
            ==> #[trigger] receive.requires((event,)),
        forall|event:T| request == Ok::<_, E>(Request::Event(event))
            && #[trigger] receive.ensures((event,), Ok(())) ==> accept.requires(()),
    ensures match request {
        Err(e) => out == Err::<bool, E>(e),
        Ok(Request::Finish) => out == Ok::<bool, E>(false),
        Ok(Request::Event(event)) => match out {
            Ok(more) => more && receive.ensures((event,), Ok(())) && accept.ensures((), Ok(())),
            Err(e) => receive.ensures((event,), Err(e)) ||
                (receive.ensures((event,), Ok(())) && accept.ensures((), Err(e))),
        },
    },
{
    let Request::Event(event) = request? else { return Ok(false); };
    receive(event)?;
    accept()?;
    Ok(true)
}

/// The JSON reply to exactly one write or flush on the producer's sink.
#[cfg_attr(not(verus_keep_ghost), derive(serde::Deserialize))]
#[cfg_attr(not(verus_keep_ghost), serde(rename_all = "snake_case", deny_unknown_fields))]
pub enum Acknowledgment {
    Ok,
    Error { native_code: Option<i32>, kind: String, custom_source: bool, message: String },
}

pub fn acknowledged<E, R, N, W>(sent: Result<(), E>, read: R, native: N, writer: W) -> (out: Result<(), E>)
where
    R: FnOnce() -> Result<Acknowledgment, E>, N: FnOnce(i32) -> E, W: FnOnce(String, bool, String) -> E,
    requires read.requires(()), forall|n:i32| native.requires((n,)),
        forall|k:String, c:bool, m:String| writer.requires((k,c,m)),
    ensures match sent {
        Err(e) => out == Err::<(), E>(e),
        Ok(()) => exists|reply: Result<Acknowledgment,E>| #[trigger] read.ensures((),reply) &&
            match reply {
                Err(e) => out == Err::<(),E>(e),
                Ok(Acknowledgment::Ok) => out == Ok::<(),E>(()),
                Ok(Acknowledgment::Error { native_code, kind, custom_source, message }) =>
                    match out {
                        Err(e) => match native_code {
                            Some(n) => native.ensures((n,), e),
                            None => writer.ensures((kind,custom_source,message), e),
                        },
                        Ok(()) => false,
                    }
            }
    },
{
    sent?;
    match read()? {
        Acknowledgment::Ok => Ok(()),
        Acknowledgment::Error { native_code, kind, custom_source, message } => Err(match native_code {
            Some(n) => native(n),
            None => writer(kind, custom_source, message),
        }),
    }
}

/// Keep a stream failure first, followed by every original finish failure in order.
pub fn ordered_errors<T>(stream: Option<T>, mut finished: Vec<T>) -> (out: Vec<T>)
    ensures out@ == match stream { None => finished@, Some(error) => seq![error] + finished@ },
{
    if let Some(error) = stream { finished.insert(0, error); }
    finished
}

/// Only a delivered terminal reply can yield a protocol status.
pub fn delivery_status<T, E>(errors: &[T], delivered: Result<(), E>) -> (out: Result<u8, E>)
    ensures out == match delivered {
        Err(error) => Err::<u8, E>(error),
        Ok(()) => Ok::<u8, E>(if errors.len() == 0 { 0u8 } else { 2u8 }),
    },
{
    match delivered {
        Err(error) => Err(error),
        Ok(()) => Ok(if errors.is_empty() { 0 } else { 2 }),
    }
}
}

#[cfg(not(verus_keep_ghost))]
use crate::{
    error::{ErrorRecord, ErrorSchema, Failure, NativeIoError, RecordedError, WriterError},
    logging::{Level, Logger},
    runtime,
};
#[cfg(not(verus_keep_ghost))]
use serde::{Serialize, de::DeserializeOwned};
#[cfg(not(verus_keep_ghost))]
use std::{
    fs::File,
    io::{self, BufRead, BufWriter, Write},
    os::fd::AsFd,
    path::Path,
    sync::{Arc, Mutex},
};
#[cfg(not(verus_keep_ghost))]
use tracing_tunnel::{TracingEvent, TracingEventReceiver};

#[cfg(not(verus_keep_ghost))]
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Reply<'a> {
    Ready,
    Accepted,
    Write(&'a str),
    Flush,
    Finished(&'a [ErrorRecord]),
}

#[cfg(not(verus_keep_ghost))]
struct Channel<R, W> {
    input: R,
    output: W,
}

#[cfg(not(verus_keep_ghost))]
impl<R: BufRead, W: Write> Channel<R, W> {
    // verus-boundary 8b090d0f01aa00a4a00fa0ebb8e93172e014a7e058178d461a1f6c54c16f7ccd Supply the read count, EOF constructor and Serde decoder to decode_line.
    fn read<T: DeserializeOwned>(&mut self) -> io::Result<T> {
        let mut line = String::new();
        decode_line(
            self.input.read_line(&mut line),
            || io::Error::new(io::ErrorKind::UnexpectedEof, "trace channel closed"),
            || serde_json::from_str(&line).map_err(io::Error::other),
        )
    }

    // verus-boundary 4f26a47e40973b1419c562df413bd23523f6daa8fbc161a25bcc747d5dc68050 Encodes the Serde reply and feeds native channel operations to write_and_flush.
    fn send(&mut self, reply: Reply<'_>) -> io::Result<()> {
        let mut bytes = serde_json::to_vec(&reply)?;
        bytes.push(b'\n');
        crate::verified_runtime::write_and_flush(
            &mut self.output,
            |writer| {
                let result = writer.write_all(&bytes);
                (writer, result)
            },
            |writer| {
                let result = writer.flush();
                (writer, result)
            },
        )
        .1
    }

    // verus-boundary 637d732f51200ef14d9ba305ef9395834a5e76919d16de1898285b3e3579ffa8 Sends the terminal error records and passes delivery to delivery_status.
    fn finish(&mut self, errors: &[ErrorRecord]) -> io::Result<u8> {
        delivery_status(errors, self.send(Reply::Finished(errors)))
    }

    // verus-boundary 8f6369ccec9b5133fe2f6f2d526dabf6f8e3db6497f11ed2666592d66beb3bfb Provides a channel round trip and native OS error constructors to acknowledged.
    fn publish(&mut self, reply: Reply<'_>) -> io::Result<()> {
        acknowledged(
            self.send(reply),
            || self.read(),
            io::Error::from_raw_os_error,
            |kind, custom_source, message| {
                io::Error::other(WriterError {
                    kind,
                    custom_source,
                    message,
                })
            },
        )
    }
}

#[cfg(not(verus_keep_ghost))]
struct ExplicitSink<R, W>(Arc<Mutex<Channel<R, W>>>);

#[cfg(not(verus_keep_ghost))]
impl<R: BufRead, W: Write> Write for ExplicitSink<R, W> {
    // verus-boundary 82e59c27d99571a257255c76011c824c10ba721b6f3d2fc66f214ae38829fa49 Converts trace bytes to UTF-8 and sends the writer request through the shared channel lock.
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let record = std::str::from_utf8(bytes).map_err(io::Error::other)?;
        self.0.lock().unwrap().publish(Reply::Write(record))?;
        Ok(bytes.len())
    }

    // verus-boundary 0f1b6185c1e83854a6684929a182c72b385f3cff68fb0afaf430589bd82f2de7 Sends the flush request under the channel mutex and waits for acknowledgment.
    fn flush(&mut self) -> io::Result<()> {
        self.0.lock().unwrap().publish(Reply::Flush)
    }
}

#[cfg(not(verus_keep_ghost))]
// verus-boundary 68ca496a034aa75b3ba0f20b2a354a636fc4ba4dae5588c2fa8e9bc6c2bd2968 Instantiates the tracing-tunnel receiver with the native default registries.
pub(super) fn receiver() -> TracingEventReceiver {
    TracingEventReceiver::new(Default::default(), Default::default(), Default::default())
}

/// Use the OS writer so a lost stdout is reported even for a read-only descriptor.
#[cfg(not(verus_keep_ghost))]
// verus-boundary c119cdeb42e52ca0fe72711012a8117b1022955daa49fddf0cc15ea4fccf9f9a Duplicates the caller's file descriptor and supplies its buffered writer to the channel.
pub fn serve_to_fd(
    root: Option<&Path>,
    producer: &str,
    input: impl BufRead + Send + 'static,
    output: impl AsFd,
) -> io::Result<u8> {
    let file = File::from(output.as_fd().try_clone_to_owned()?);
    serve(root, producer, input, BufWriter::new(file))
}

/// Replay producer events and deliver the recorded errors in the final reply.
/// After that reply is flushed, return status 0 for success or 2 for recorded errors.
#[cfg(not(verus_keep_ghost))]
// verus-boundary ffe064aa97a08842370b59a4f84c8e0cbbdfdd3676d42cb65001ca7038c66cda Bind the channel, native subscriber and reply sink to replay_step until external input stops, and supply errors to ordered_errors.
pub fn serve(
    root: Option<&Path>,
    producer: &str,
    input: impl BufRead + Send + 'static,
    output: impl Write + Send + 'static,
) -> io::Result<u8> {
    let channel = Arc::new(Mutex::new(Channel { input, output }));
    let sink = ExplicitSink(channel.clone());
    let chosen = match root {
        Some(root) => runtime::logger(root, producer, Level::INFO, sink),
        None => Ok(Logger::new(
            producer,
            Level::INFO,
            Box::new(sink) as Box<dyn Write + Send>,
        )),
    };
    let logger = match chosen {
        Ok(logger) => logger,
        Err(error) => return channel.lock().unwrap().finish(&[error.record()]),
    };
    channel.lock().unwrap().send(Reply::Ready)?;
    let stream = logger.run(|| -> io::Result<()> {
        let mut receiver = receiver();
        loop {
            // Drop the channel lock before invoking the receiver, which can write to this sink.
            let request = channel.lock().unwrap().read::<Request<TracingEvent>>();
            if !replay_step(
                request,
                |event| receiver.try_receive(event).map_err(io::Error::other),
                || channel.lock().unwrap().send(Reply::Accepted),
            )? {
                return Ok(());
            }
        }
    });
    let stream_error = stream
        .err()
        .map(|e| Failure::wrap("E_LOG_PROTOCOL", e.to_string(), NativeIoError::new(e)).record());
    let finish_errors = logger
        .finish()
        .err()
        .into_iter()
        .flatten()
        .map(|error| ErrorRecord {
            schema: ErrorSchema::V1,
            error: error.error_node(),
        })
        .collect();
    let errors = ordered_errors(stream_error, finish_errors);
    channel.lock().unwrap().finish(&errors)
}
