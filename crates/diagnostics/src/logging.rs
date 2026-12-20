//! Structured tracing records and their explicit sink.
#[cfg(not(verus_keep_ghost))]
use crate::verus;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

verus! {

pub(crate) enum Publication<T> {
    Write,
    Blocked(T),
    Closed,
}

/// Once finished, later events are closed even if an earlier write also failed.
pub(crate) fn publication<T>(finished: bool, stopped: Option<T>) -> (out: Publication<T>)
    ensures match out {
        Publication::Write => !finished && stopped.is_none(),
        Publication::Blocked(cause) => !finished && stopped == Some(cause),
        Publication::Closed => finished,
    },
{
    if finished { return Publication::Closed; }
    match stopped {
        Some(cause) => Publication::Blocked(cause),
        None => Publication::Write,
    }
}

/// Finalize under the existing sink lock. Only the first healthy finish flushes.
pub(crate) fn begin_finish(finished: &mut bool, stopped: bool) -> (flush: bool)
    ensures *final(finished), flush == (!*old(finished) && !stopped),
{
    let flush = !*finished && !stopped;
    *finished = true;
    flush
}

/// Spans supply context even when their level would suppress a standalone event.
pub(crate) fn capture(span: bool, within_level: bool) -> (enabled: bool)
    ensures enabled == (span || within_level),
{
    span || within_level
}

/// A failed writer stays blocked. A decoding failure only extends the history.
pub(crate) fn retain_failure<T>(
    stopped: &mut Option<T>, failures: &mut Vec<T>, failed_writer: Option<T>, error: T,
)
    ensures
        *final(stopped) == if failed_writer.is_some() { failed_writer } else { *old(stopped) },
        final(failures)@ == old(failures)@.push(error),
{
    if failed_writer.is_some() { *stopped = failed_writer; }
    failures.push(error);
}

pub(crate) fn finish_result<T>(failures: Vec<T>) -> (result: Result<(), Vec<T>>)
    ensures match result {
        Ok(()) => failures.len() == 0,
        Err(list) => failures.len() > 0 && list@ == failures@,
    },
{
    if failures.is_empty() { Ok(()) } else { Err(failures) }
}

pub(crate) enum ReservedFailure<V, E> {
    Field(&'static str, V),
    Decode(E),
}

pub(crate) open spec fn text_or_default<V>(input: Option<Result<String, V>>, fallback: &str, text: String) -> bool {
    match input {
        None => text@ == fallback@,
        Some(Ok(value)) => text == value,
        Some(Err(_)) => false,
    }
}

/// Select the first field error and interpret error JSON only after the text fields succeed.
pub(crate) fn resolve_reserved<V, R, E, P>(
    identity: Option<Result<String, V>>, message: Option<Result<String, V>>,
    error: Option<Result<String, V>>, parse: P,
) -> (out: Result<(String, String, Option<R>), ReservedFailure<V, E>>)
    where P: FnOnce(String) -> Result<R, E>,
    requires forall|raw: String| parse.requires((raw,)),
    ensures
        match (identity, message, error) {
            (Some(Err(value)), _, _) => out == Err::<(String, String, Option<R>), _>(ReservedFailure::<V, E>::Field("event_id", value)),
            (_, Some(Err(value)), _) => out == Err::<(String, String, Option<R>), _>(ReservedFailure::<V, E>::Field("message", value)),
            (_, _, Some(Err(value))) => out == Err::<(String, String, Option<R>), _>(ReservedFailure::<V, E>::Field("chrono_error", value)),
            (id, msg, raw) => match out {
                Ok((i, m, r)) => text_or_default(id, "tracing.external", i) && text_or_default(msg, "", m)
                    && match (raw, r) {
                        (None, None) => true,
                        (Some(Ok(text)), Some(record)) => parse.ensures((text,), Ok::<R, E>(record)),
                        _ => false,
                    },
                Err(ReservedFailure::Decode(failure)) => match raw {
                    Some(Ok(text)) => parse.ensures((text,), Err::<R, E>(failure)),
                    _ => false,
                },
                _ => false,
            },
        },
{
    let id = match identity {
        None => "tracing.external".to_string(),
        Some(Ok(text)) => text,
        Some(Err(value)) => return Err(ReservedFailure::Field("event_id", value)),
    };
    let msg = match message {
        None => "".to_string(),
        Some(Ok(text)) => text,
        Some(Err(value)) => return Err(ReservedFailure::Field("message", value)),
    };
    let record = match error {
        None => None,
        Some(Err(value)) => return Err(ReservedFailure::Field("chrono_error", value)),
        Some(Ok(text)) => match parse(text) {
            Ok(parsed) => Some(parsed),
            Err(failure) => return Err(ReservedFailure::Decode(failure)),
        },
    };
    Ok((id, msg, record))
}

}

#[cfg(not(verus_keep_ghost))]
use crate::error::{Context, ErrorNode, ErrorRecord, RecordedError, io_error_node};
#[cfg(not(verus_keep_ghost))]
use serde::{Deserialize, Serialize};
#[cfg(not(verus_keep_ghost))]
use serde_json::{Map, Value};
#[cfg(not(verus_keep_ghost))]
use std::error::Error;
#[cfg(not(verus_keep_ghost))]
use std::fmt;
#[cfg(not(verus_keep_ghost))]
use std::io::{self, Write};
#[cfg(not(verus_keep_ghost))]
use std::sync::{Arc, Mutex};
#[cfg(not(verus_keep_ghost))]
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
#[cfg(not(verus_keep_ghost))]
pub use tracing::Level;
#[cfg(not(verus_keep_ghost))]
use tracing::{
    Dispatch, Event, Metadata, Subscriber,
    field::{Field, Visit},
    span::{Attributes, Id, Record},
};
#[cfg(not(verus_keep_ghost))]
use tracing_subscriber::{
    Layer, Registry, layer::Context as LayerContext, prelude::*, registry::LookupSpan,
};

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[cfg(not(verus_keep_ghost))]
pub enum LogSchema {
    #[serde(rename = "chrono-log/v1")]
    V1,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
#[cfg(not(verus_keep_ghost))]
pub struct LogRecord {
    pub schema: LogSchema,
    pub timestamp: String,
    pub level: String,
    pub producer: String,
    pub event: String,
    pub message: String,
    pub context: Context,
    pub fields: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorRecord>,
}

#[derive(Debug)]
#[cfg(not(verus_keep_ghost))]
pub enum LogIoPhase {
    Write,
    Flush,
}

#[derive(Debug)]
#[cfg(not(verus_keep_ghost))]
pub enum LogFailure {
    Io {
        source: io::Error,
        phase: LogIoPhase,
        attempted_record: Option<Vec<u8>>,
    },
    Json {
        source: serde_json::Error,
        observed_fields: Map<String, Value>,
    },
    Time(time::error::Format),
    InvalidField {
        field: &'static str,
        observed: Value,
    },
    Blocked {
        source: Arc<LogFailure>,
        attempted_record: Vec<u8>,
    },
    Closed {
        attempted_record: Vec<u8>,
    },
}

#[cfg(not(verus_keep_ghost))]
impl RecordedError for LogFailure {
    // verus-boundary 5b3d3950475ce272fbd161e60b9bf12ac1c7f1c54e53abc690c41ffc1cac889f Maps IO phases, attempted bytes and native parser or clock errors into the wire error context.
    fn error_node(&self) -> ErrorNode {
        let (code, source, context) = match self {
            Self::Io {
                source,
                phase,
                attempted_record,
            } => {
                let mut context = Context::new();
                context.insert(
                    "phase".into(),
                    match phase {
                        LogIoPhase::Write => "write",
                        LogIoPhase::Flush => "flush",
                    }
                    .into(),
                );
                if let Some(bytes) = attempted_record {
                    context.insert("attempted_record".into(), bytes.clone().into());
                }
                ("E_LOG_IO", Some(Box::new(io_error_node(source))), context)
            }
            Self::Json {
                source,
                observed_fields,
            } => {
                let mut context = Context::new();
                context.insert("observed_fields".into(), observed_fields.clone().into());
                ("E_LOG_JSON", Some(Box::new(source.error_node())), context)
            }
            Self::Time(source) => (
                "E_LOG_TIME",
                Some(Box::new(ErrorNode::new(
                    std::any::type_name::<time::error::Format>().into(),
                    "native".into(),
                    source.to_string(),
                    Context::new(),
                ))),
                Context::new(),
            ),
            Self::InvalidField { field, observed } => {
                let mut context = Context::new();
                context.insert("field".into(), (*field).into());
                context.insert("observed".into(), observed.clone());
                ("E_LOG_FIELD", None, context)
            }
            Self::Blocked {
                source,
                attempted_record,
            } => (
                "E_LOG_BLOCKED",
                Some(Box::new(source.error_node())),
                [("attempted_record".into(), attempted_record.clone().into())]
                    .into_iter()
                    .collect(),
            ),
            Self::Closed { attempted_record } => (
                "E_LOG_CLOSED",
                None,
                [("attempted_record".into(), attempted_record.clone().into())]
                    .into_iter()
                    .collect(),
            ),
        };
        ErrorNode::assemble(
            std::any::type_name::<Self>().into(),
            code.into(),
            self.to_string(),
            context,
            source,
            None,
            None,
            Vec::new(),
        )
    }
}

#[cfg(not(verus_keep_ghost))]
impl RecordedError for Arc<LogFailure> {
    // verus-boundary f9ce3c1d4fe91241ab86985e834b95ece950fd29f7212bd60804ac9b977aaee9 Borrows the concrete log failure behind the shared Arc for serialization.
    fn error_node(&self) -> ErrorNode {
        self.as_ref().error_node()
    }
}

#[cfg(not(verus_keep_ghost))]
impl fmt::Display for LogFailure {
    // verus-boundary 80352daee0e04726cdf2cc1fceca496615a2f1bd96237e66dfd3588c0c1da3a6 Renders each native failure through the caller's fmt::Formatter.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { source, .. } => write!(f, "log sink failed: {source}"),
            Self::Json { source, .. } => write!(f, "log record JSON failed: {source}"),
            Self::Time(source) => write!(f, "log timestamp failed: {source}"),
            Self::InvalidField { field, .. } => write!(f, "invalid structured log field {field}"),
            Self::Blocked { .. } => {
                f.write_str("log sink is unavailable after its original failure")
            }
            Self::Closed { .. } => f.write_str("log event arrived after the sink was finalized"),
        }
    }
}

#[cfg(not(verus_keep_ghost))]
impl Error for LogFailure {
    // verus-boundary 00f4f1aea284382d778e8ca955f6834be257861eb67841b5ca4ca9c21e3e653c Exposes the IO, JSON, clock or prior writer cause as dyn Error.
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Json { source, .. } => Some(source),
            Self::Time(source) => Some(source),
            Self::InvalidField { .. } => None,
            Self::Blocked { source, .. } => Some(source.as_ref()),
            Self::Closed { .. } => None,
        }
    }
}

#[derive(Default)]
#[cfg(not(verus_keep_ghost))]
struct Fields(Map<String, Value>);

#[cfg(not(verus_keep_ghost))]
impl Visit for Fields {
    // verus-boundary c3ada218b33309676b8cfa3f14623661ce280e720f575f406b22dec3cdca3e6b Stores the tracing boolean in the JSON map under its field name.
    fn record_bool(&mut self, field: &Field, value: bool) {
        self.0.insert(field.name().into(), value.into());
    }
    // verus-boundary 0ecf2062b13e4fbe20669cb90d101764a794bbecbe4e8d20488759d04f5967f2 Converts the tracing signed integer to a Serde value under its original name.
    fn record_i64(&mut self, field: &Field, value: i64) {
        self.0.insert(field.name().into(), value.into());
    }
    // verus-boundary 65cf23e4bebf8f79541da163b52c30f2bc4d7333c507f7c18a2cd60033520b79 Converts the tracing unsigned integer to a Serde value under its original name.
    fn record_u64(&mut self, field: &Field, value: u64) {
        self.0.insert(field.name().into(), value.into());
    }
    // verus-boundary 53db20894407596343f3c59d98575a25f5ab8cd2d683894e0e7be0b6e5f3c12d Uses the JSON number conversion and records unrepresentable floats as native text.
    fn record_f64(&mut self, field: &Field, value: f64) {
        self.0.insert(
            field.name().into(),
            serde_json::Number::from_f64(value)
                .map(Value::Number)
                .unwrap_or_else(|| Value::String(value.to_string())),
        );
    }
    // verus-boundary ea75f6c98d5101d7ab5a3a6a88b9b1600d31ec118294743bde979eb907bf435e Copies a borrowed tracing string into the event JSON map.
    fn record_str(&mut self, field: &Field, value: &str) {
        self.0.insert(field.name().into(), value.into());
    }
    // verus-boundary f75bdf50a98c7fe77cf35e171f173f29b3062eb218d1dd69e7e1e8c0df9cc075 Keeps an out-of-range signed integer as decimal text when Serde rejects it.
    fn record_i128(&mut self, field: &Field, value: i128) {
        let value = serde_json::Number::from_i128(value)
            .map(Value::Number)
            .unwrap_or_else(|| Value::String(value.to_string()));
        self.0.insert(field.name().into(), value);
    }
    // verus-boundary 8eca938f1a7e1a006fda73cc1d6ae1557ba05572dd8d0a6acdddd80c9f2ee9d1 Keeps an out-of-range unsigned integer as decimal text when Serde rejects it.
    fn record_u128(&mut self, field: &Field, value: u128) {
        let value = serde_json::Number::from_u128(value)
            .map(Value::Number)
            .unwrap_or_else(|| Value::String(value.to_string()));
        self.0.insert(field.name().into(), value);
    }
    // verus-boundary 99e7036b4903b1715716e7bf9d78fe9e27ef9bfe8577d25d4f34e17dc205febc Formats the dynamic tracing Debug value into the JSON map.
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.0
            .insert(field.name().into(), format!("{value:?}").into());
    }
}

#[cfg(not(verus_keep_ghost))]
struct Sink<W> {
    writer: W,
    failures: Vec<Arc<LogFailure>>,
    stopped: Option<Arc<LogFailure>>,
    finished: bool,
}

#[cfg(not(verus_keep_ghost))]
struct LogLayer<W> {
    producer: String,
    max_level: Level,
    sink: Arc<Mutex<Sink<W>>>,
}

#[cfg(not(verus_keep_ghost))]
// verus-boundary 57877b2201509588b4e17d2eb29cafe1def43c83e643b81fd30750ce469a8396 Removes a Serde field and passes the string or original non-string value to resolve_reserved.
fn take_reserved(
    fields: &mut Map<String, Value>,
    key: &'static str,
) -> Option<Result<String, Value>> {
    fields.remove(key).map(|value| match value {
        Value::String(text) => Ok(text),
        other => Err(other),
    })
}

#[cfg(not(verus_keep_ghost))]
impl<W: Write> LogLayer<W> {
    // verus-boundary 831c3de9b406339204bd0bfdd9796888c973645f8736264c07c0aee2325bfcc4 Locks the sink, encodes JSON and feeds native write and flush results to publication, write_and_flush and retain_failure.
    fn publish(&self, record: Result<LogRecord, LogFailure>) {
        let mut sink = self.sink.lock().expect("diagnostic sink mutex");
        let result = record.and_then(|record| {
            let mut bytes = serde_json::to_vec(&record).map_err(|source| LogFailure::Json {
                source,
                observed_fields: record.fields,
            })?;
            bytes.push(b'\n');
            match publication(sink.finished, sink.stopped.as_ref()) {
                Publication::Closed => {
                    return Err(LogFailure::Closed {
                        attempted_record: bytes,
                    });
                }
                Publication::Blocked(source) => {
                    return Err(LogFailure::Blocked {
                        source: source.clone(),
                        attempted_record: bytes,
                    });
                }
                Publication::Write => {}
            }
            let (_, result) = crate::verified_runtime::write_and_flush(
                &mut sink.writer,
                |writer| {
                    let write = writer.write_all(&bytes).map_err(|e| (LogIoPhase::Write, e));
                    (writer, write)
                },
                |writer| {
                    let flush = writer.flush().map_err(|e| (LogIoPhase::Flush, e));
                    (writer, flush)
                },
            );
            result.map_err(|(phase, source)| LogFailure::Io {
                source,
                phase,
                attempted_record: Some(bytes),
            })
        });
        if let Err(error) = result {
            let error = Arc::new(error);
            let failed_writer =
                matches!(error.as_ref(), LogFailure::Io { .. }).then(|| error.clone());
            let Sink {
                stopped, failures, ..
            } = &mut *sink;
            retain_failure(stopped, failures, failed_writer, error);
        }
    }
}

#[cfg(not(verus_keep_ghost))]
impl<S, W> Layer<S> for LogLayer<W>
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
    W: Write + Send + 'static,
{
    // verus-boundary 4df6f03406f94c616509cc9087578a4c4fde1c01c656a0e80038e08c482c93a1 Supplies tracing metadata and native Level ordering to capture.
    fn enabled(&self, metadata: &Metadata<'_>, _context: LayerContext<'_, S>) -> bool {
        capture(metadata.is_span(), *metadata.level() <= self.max_level)
    }

    // verus-boundary d220a9bf4ca1cb17e9dbc9f7979df2d3eec4a40ea88180be8246a0862e44f090 Collects tracing attributes in the subscriber's extension store for this span ID.
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: LayerContext<'_, S>) {
        let mut fields = Fields::default();
        attributes.record(&mut fields);
        if let Some(span) = context.span(id) {
            span.extensions_mut().insert(fields);
        }
    }

    // verus-boundary 56dfa0f5000edce0b3cfd747f77627664b95639a0003fa87945902a4accc46a8 Writes tracing field updates to the matching subscriber span extension.
    fn on_record(&self, id: &Id, values: &Record<'_>, context: LayerContext<'_, S>) {
        if let Some(span) = context.span(id) {
            if let Some(fields) = span.extensions_mut().get_mut::<Fields>() {
                values.record(fields);
            }
        }
    }

    // verus-boundary 668f5c8050e158c80c5f82b0d10b31fd97862b0d09f1dc46dd5111479af0382a Reads the tracing scope, clock and event fields and feeds capture and resolve_reserved before JSON publication.
    fn on_event(&self, event: &Event<'_>, context: LayerContext<'_, S>) {
        // A replaying dispatcher can submit events directly without calling enabled.
        if !capture(false, *event.metadata().level() <= self.max_level) {
            return;
        }
        let mut fields = Fields::default();
        event.record(&mut fields);
        let mut inherited = Context::new();
        if let Some(scope) = context.event_scope(event) {
            for span in scope.from_root() {
                if let Some(fields) = span.extensions().get::<Fields>() {
                    inherited.extend(fields.0.clone());
                }
            }
        }
        self.publish((|| {
            let (identity, message, error) = resolve_reserved(
                take_reserved(&mut fields.0, "event_id"),
                take_reserved(&mut fields.0, "message"),
                take_reserved(&mut fields.0, "chrono_error"),
                |raw| {
                    serde_json::from_str(&raw).map_err(|source| LogFailure::Json {
                        source,
                        observed_fields: Map::from_iter([("chrono_error".into(), raw.into())]),
                    })
                },
            )
            .map_err(|failure| match failure {
                ReservedFailure::Field(field, observed) => {
                    LogFailure::InvalidField { field, observed }
                }
                ReservedFailure::Decode(error) => error,
            })?;
            fields
                .0
                .insert("target".into(), event.metadata().target().into());
            Ok(LogRecord {
                schema: LogSchema::V1,
                timestamp: OffsetDateTime::now_utc()
                    .format(&Rfc3339)
                    .map_err(LogFailure::Time)?,
                level: event.metadata().level().as_str().to_ascii_lowercase(),
                producer: self.producer.clone(),
                event: identity,
                message,
                context: inherited,
                fields: fields.0,
                error,
            })
        })());
    }
}

/// Keep the logger until all instrumented work joins, then inspect finish().
/// A dispatcher clone is the explicit handoff for another thread or task.
#[cfg(not(verus_keep_ghost))]
pub struct Logger<W> {
    dispatch: Dispatch,
    // tracing-core 0.1.36's single-dispatch fast path registers new callsites
    // against the calling thread, which may have no scoped subscriber. Keep
    // two registrations of the same subscriber alive so registration consults
    // the live subscribers even on unrelated, uninstrumented threads. Neither
    // registration changes the thread's default dispatcher or duplicates events.
    _callsite_dispatch: Dispatch,
    sink: Arc<Mutex<Sink<W>>>,
}

#[cfg(not(verus_keep_ghost))]
impl<W: Write + Send + 'static> Logger<W> {
    // verus-boundary 3422db4774e11e113b33b27d10c369dcfcd63dc83989a1df835c76c50ef3e84c Binds the native writer mutex and registers both tracing dispatch handles with the subscriber.
    pub fn new(producer: impl Into<String>, max_level: Level, writer: W) -> Self {
        let sink = Arc::new(Mutex::new(Sink {
            writer,
            failures: Vec::new(),
            stopped: None,
            finished: false,
        }));
        let layer = LogLayer {
            producer: producer.into(),
            max_level,
            sink: sink.clone(),
        };
        let subscriber = Arc::new(Registry::default().with(layer));
        Self {
            dispatch: Dispatch::new(subscriber.clone()),
            _callsite_dispatch: Dispatch::new(subscriber),
            sink,
        }
    }

    // verus-boundary 3b93710f611d2ca89f6d1e0920ae83d9383bf77d8f1614dd82730691c936d7e0 Clones the subscriber Dispatch for transfer to another execution context.
    pub fn dispatch(&self) -> Dispatch {
        self.dispatch.clone()
    }

    // verus-boundary 93ff310881809fb55acb838f5b5a1fd903ce18f9daf8ad1af8f5da5ddf3a83f4 Installs the tracing thread-local dispatcher for the caller's callback.
    pub fn run<T>(&self, work: impl FnOnce() -> T) -> T {
        tracing::dispatcher::with_default(&self.dispatch, work)
    }

    /// Retain every original failure; repeated inspection cannot erase one.
    // verus-boundary f60ee26ad0182eb377b401c2d20e1011846294e0dac0c0a5f50252d3a2489aaa Feeds native flush failures under the sink mutex to begin_finish, retain_failure and finish_result.
    pub fn finish(&self) -> Result<(), Vec<Arc<LogFailure>>> {
        let mut sink = self.sink.lock().expect("diagnostic sink mutex");
        let stopped = sink.stopped.is_some();
        if begin_finish(&mut sink.finished, stopped) {
            if let Err(source) = sink.writer.flush() {
                let failure = Arc::new(LogFailure::Io {
                    source,
                    phase: LogIoPhase::Flush,
                    attempted_record: None,
                });
                let Sink {
                    stopped, failures, ..
                } = &mut *sink;
                retain_failure(stopped, failures, Some(failure.clone()), failure);
            }
        }
        finish_result(sink.failures.clone())
    }
}

#[cfg(not(verus_keep_ghost))]
impl Logger<io::Stderr> {
    // verus-boundary 1398443fb83ba5317ca9a7751eab7705ce6d2a4341391468e2d8e67bcac580f7 Opens the process stderr sink at tracing INFO for the supplied producer.
    pub fn stderr(producer: impl Into<String>) -> Self {
        Self::new(producer, Level::INFO, io::stderr())
    }
}

/// Publish an already structured domain failure through the same tracing layer.
#[cfg(not(verus_keep_ghost))]
// verus-boundary 5b7b22fc002d0b0647ff05336b69a4080bd6a9bd14c84467d6c4a2e12a2aff32 Adapts a structured error to the tracing ERROR event entry.
pub fn failure(event: &str, message: &str, record: &ErrorRecord) -> Result<(), serde_json::Error> {
    record_error(Level::ERROR, event, message, record)
}

/// Recovery and handling events keep their original error at the actual event level.
#[cfg(not(verus_keep_ghost))]
// verus-boundary 5453b1b56cdcb4d33fec373e39c8e57b5410e349de945d79d2951a373c83a17f Serializes the wire error and invokes the static tracing callsite for the supplied level.
pub fn record_error(
    level: Level,
    event: &str,
    message: &str,
    record: &ErrorRecord,
) -> Result<(), serde_json::Error> {
    let encoded = serde_json::to_string(record)?;
    macro_rules! emit {
        ($level:expr) => {
            tracing::event!(target: "chrono", $level, event_id = event, message = message, chrono_error = encoded.as_str())
        };
    }
    match level {
        Level::ERROR => emit!(Level::ERROR),
        Level::WARN => emit!(Level::WARN),
        Level::INFO => emit!(Level::INFO),
        Level::DEBUG => emit!(Level::DEBUG),
        Level::TRACE => emit!(Level::TRACE),
    }
    Ok(())
}
