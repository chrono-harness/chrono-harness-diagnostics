pub mod cause {
    #[cfg(not(verus_keep_ghost))]
    use crate::verus;
    #[cfg(verus_keep_ghost)]
    use vstd::prelude::*;

    verus! {
    pub enum IoCause<A, C, J> {
        Application(A),
        Channel(C),
        Serialization(J),
        Opaque,
        None,
    }

    /// std::io supplies the presence flag and the checked downcasts of its single source.
    pub fn select_io_cause<A, C, J>(present: bool, application: Option<A>, channel: Option<C>,
        serialization: Option<J>, custom_writer: Option<bool>) -> (result: IoCause<A, C, J>)
        ensures result == match application {
            Some(x) => IoCause::Application(x),
            None => match channel {
                Some(x) => IoCause::Channel(x),
                None => match serialization {
                    Some(x) => IoCause::Serialization(x),
                    None => if present && custom_writer != Some(false) { IoCause::Opaque } else { IoCause::None },
                },
            },
        },
    {
        if let Some(x) = application { return IoCause::Application(x); }
        if let Some(x) = channel { return IoCause::Channel(x); }
        if let Some(x) = serialization { return IoCause::Serialization(x); }
        if present && custom_writer != Some(false) { IoCause::Opaque } else { IoCause::None }
    }
    }
}

#[cfg(not(verus_keep_ghost))]
use serde::{Deserialize, Serialize};
#[cfg(not(verus_keep_ghost))]
use serde_json::Value;
#[cfg(not(verus_keep_ghost))]
use std::collections::BTreeMap;
#[cfg(not(verus_keep_ghost))]
use std::error::Error as StdError;
#[cfg(not(verus_keep_ghost))]
use std::fmt;
#[cfg(not(verus_keep_ghost))]
use std::io;

#[cfg(not(verus_keep_ghost))]
pub type Context = BTreeMap<String, Value>;

#[cfg(not(verus_keep_ghost))]
pub type ErrorNode = crate::verified_error::ErrorNode<Context>;
#[cfg(not(verus_keep_ghost))]
pub type RelatedError = crate::verified_error::RelatedError<Context>;

#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum ErrorSchema {
    #[serde(rename = "chrono-error/v1")]
    V1,
}

#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ErrorRecord {
    pub schema: ErrorSchema,
    pub error: ErrorNode,
}

/// An error and the record produced by its concrete owner travel together.
/// This trait deliberately does not guess a concrete type from erased Display text.
#[cfg(not(verus_keep_ghost))]
pub trait RecordedError: StdError + Send + Sync + 'static {
    fn error_node(&self) -> ErrorNode;
}

/// Adopts a native IO error without replacing its typed value with Display text.
#[cfg(not(verus_keep_ghost))]
#[derive(Debug)]
pub struct NativeIoError {
    source: io::Error,
}

#[cfg(not(verus_keep_ghost))]
impl NativeIoError {
    // verus-boundary 90d45d9752c61ba1f926a4e219309a3f2360903c0e551897ed0ef2888f9b3232 Takes ownership of the concrete std::io::Error, including its OS payload.
    pub fn new(source: io::Error) -> Self {
        Self { source }
    }

    // verus-boundary 6981f3d7f0a36f54b9e68175a29fd9b5e7e67447e48424656c63285c745b1b50 Borrows the original std::io::Error for inspection by native callers.
    pub fn as_io_error(&self) -> &io::Error {
        &self.source
    }

    // verus-boundary f048c4a651365c8225d62ad7235a5a37016fae14e9b790042bfcd91e5741bd1b Returns ownership of the native error without reconstructing it from text.
    pub fn into_io_error(self) -> io::Error {
        self.source
    }
}

#[cfg(not(verus_keep_ghost))]
impl fmt::Display for NativeIoError {
    // verus-boundary 3a6962a72d23287e073aa4580da2226c095aa87255f29b92bfc16d150a9bd40c Delegates to the formatter of the stored std::io::Error.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.source.fmt(formatter)
    }
}

#[cfg(not(verus_keep_ghost))]
impl StdError for NativeIoError {
    // verus-boundary 96c0ef2549aa07a3b2b0005a147faee9e8b0c2d9c387033162e085fc633cbdc4 Exposes the native error through the std::error::Error trait object.
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.source)
    }
}

/// OS errors can be reconstructed by code. A caller-created IO error carries
/// its original kind and presence of an opaque source across the writer boundary.
#[cfg(not(verus_keep_ghost))]
#[derive(Debug)]
pub(crate) struct WriterError {
    pub kind: String,
    pub message: String,
    pub custom_source: bool,
}

#[cfg(not(verus_keep_ghost))]
impl fmt::Display for WriterError {
    // verus-boundary c8f90413d4e76ac988e636b35ed7b110542b0f8dec54571bd8200629db5e140f Writes the remote writer message to the supplied fmt::Formatter.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
#[cfg(not(verus_keep_ghost))]
impl StdError for WriterError {}

#[cfg(not(verus_keep_ghost))]
// verus-boundary 8986b62853f9c68b255cc18d102ff57d70ed1bfc61b163dd751143fe6ae250c2 Downcasts the std::io source to recover a transported writer kind or reads ErrorKind.
fn io_kind(error: &io::Error) -> String {
    error
        .get_ref()
        .and_then(|source| source.downcast_ref::<WriterError>())
        .map(|source| source.kind.clone())
        .unwrap_or_else(|| format!("{:?}", error.kind()))
}

#[cfg(not(verus_keep_ghost))]
impl RecordedError for tracing_tunnel::ReceiveError {
    // verus-boundary e35dac1da0d42c9d841f348cb26f8fd4b8bc833c38329e1190ffa79ee2d047ed Maps tracing-tunnel receive variants and native identifiers to the wire context.
    fn error_node(&self) -> ErrorNode {
        use tracing_tunnel::ReceiveError::*;
        let mut context = Context::new();
        let code = match self {
            UnknownMetadataId(id) => {
                context.insert("metadata_id".into(), (*id).into());
                "tracing::UnknownMetadataId"
            }
            UnknownSpanId(id) => {
                context.insert("span_id".into(), (*id).into());
                "tracing::UnknownSpanId"
            }
            TooManyValues { max, actual } => {
                context.insert("max".into(), (*max).into());
                context.insert("actual".into(), (*actual).into());
                "tracing::TooManyValues"
            }
            _ => "native",
        };
        ErrorNode::new(
            std::any::type_name::<Self>().into(),
            code.into(),
            self.to_string(),
            context,
        )
    }
}

#[cfg(not(verus_keep_ghost))]
impl RecordedError for serde_json::Error {
    // verus-boundary a2d9175d8d117541a14c3865dc73c1ad47c46d1b764af5f9c167dea224b4c97f Reads the Serde parser category and source position for the wire node.
    fn error_node(&self) -> ErrorNode {
        let context = [
            ("category".into(), format!("{:?}", self.classify()).into()),
            ("line".into(), self.line().into()),
            ("column".into(), self.column().into()),
        ]
        .into_iter()
        .collect();
        ErrorNode::new(
            std::any::type_name::<Self>().into(),
            "native".into(),
            self.to_string(),
            context,
        )
    }
}

#[cfg(not(verus_keep_ghost))]
// verus-boundary a8db6690fd7cd6d8387b8a5f8e9cc9011995333a15d0074d58cbb29380d33946 Supplies std::io downcasts to select_io_cause and serializes the selected cause and OS code.
pub(crate) fn io_error_node(error: &io::Error) -> ErrorNode {
    let mut context = Context::new();
    let kind = io_kind(error);
    context.insert("kind".into(), kind.clone().into());
    let source = error.get_ref();
    let causes = cause::select_io_cause(
        source.is_some(),
        source.and_then(|s| s.downcast_ref::<Failure>()),
        source.and_then(|s| s.downcast_ref::<tracing_tunnel::ReceiveError>()),
        source.and_then(|s| s.downcast_ref::<serde_json::Error>()),
        source
            .and_then(|s| s.downcast_ref::<WriterError>())
            .map(|w| w.custom_source),
    );
    use cause::IoCause;
    let recorded = match causes {
        IoCause::Application(source) => Some(source.error_node()),
        IoCause::Channel(source) => Some(source.error_node()),
        IoCause::Serialization(source) => Some(source.error_node()),
        IoCause::Opaque | IoCause::None => None,
    };
    if matches!(causes, IoCause::Opaque) {
        context.insert("custom_source".into(), "not_recorded".into());
    }
    ErrorNode::assemble(
        "std::io::Error".into(),
        format!("io::{kind}"),
        error.to_string(),
        context,
        recorded.map(Box::new),
        error.raw_os_error().map(i64::from),
        None,
        Vec::new(),
    )
}

#[cfg(not(verus_keep_ghost))]
impl RecordedError for NativeIoError {
    // verus-boundary 679f259845284f3f9a3e242e3371cc41fc2dee9be043b5b98bbc2ce2ffb45fe8 Reads type identity, Display and raw OS code for the typed native wrapper.
    fn error_node(&self) -> ErrorNode {
        ErrorNode::assemble(
            std::any::type_name::<Self>().into(),
            "E_NATIVE_IO".into(),
            self.to_string(),
            [("kind".into(), io_kind(&self.source).into())]
                .into_iter()
                .collect(),
            Some(Box::new(io_error_node(&self.source))),
            self.source.raw_os_error().map(i64::from),
            None,
            Vec::new(),
        )
    }
}

#[cfg(not(verus_keep_ghost))]
#[derive(Debug)]
pub struct Failure {
    node: ErrorNode,
    source: Option<Box<dyn RecordedError>>,
    related: Vec<(String, Box<dyn RecordedError>)>,
}

#[cfg(not(verus_keep_ghost))]
impl Failure {
    // verus-boundary 272352189b6f500fb33c4e6931463e739027d27ccd62ff880eafbfe27ba4ba59 Converts caller strings and the concrete JSON map into the verified initialize state.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        let node = ErrorNode::new(
            std::any::type_name::<Self>().into(),
            code.into(),
            message.into(),
            Context::new(),
        );
        let (node, source, related) = crate::verified_error::initialize(node);
        Self {
            node,
            source,
            related,
        }
    }

    // verus-boundary 3074de4b5b639106531ec3ab941bb84359ebf19e5192182dc97d915354acb4c4 Inserts the caller's converted serde_json value into the native context map.
    pub fn at(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.node.context.insert(name.into(), value.into());
        self
    }

    // verus-boundary 2f962d43b6d3e22bf7dd700814dbe63237f627e823d07f00021b0f2f30dfff40 Boxes the concrete RecordedError for set_source and unpacks the returned state.
    pub fn wrap(
        code: impl Into<String>,
        message: impl Into<String>,
        source: impl RecordedError,
    ) -> Self {
        let Self {
            node,
            source: previous,
            related,
        } = Self::new(code, message);
        let source: Box<dyn RecordedError> = Box::new(source);
        let (node, source, related) =
            crate::verified_error::set_source((node, previous, related), source);
        Self {
            node,
            source,
            related,
        }
    }

    // verus-boundary 8ad350369da5169aab20c79914550263bdcd8fe6f9525a5da4153d16d01fe7c8 Erases a concrete RecordedError into the trait object consumed by append_related.
    pub fn with_related(self, role: impl Into<String>, error: impl RecordedError) -> Self {
        let Self {
            node,
            source,
            related,
        } = self;
        let role = role.into();
        let error: Box<dyn RecordedError> = Box::new(error);
        let (node, source, related) =
            crate::verified_error::append_related((node, source, related), role, error);
        Self {
            node,
            source,
            related,
        }
    }

    // verus-boundary 17665e63f6f485f11f09532053f8c9d712263481ed4e4f3b9769532f37e2579c Encloses the trait-produced node in the chrono-error/v1 wire schema.
    pub fn record(&self) -> ErrorRecord {
        ErrorRecord {
            schema: ErrorSchema::V1,
            error: self.error_node(),
        }
    }

    // verus-boundary 578d541f7a26e761d135167d629d9cf8cf81aed833af1684d60fbbd7021d60ec Borrows the ordered roles and their dynamically dispatched RecordedError values.
    pub fn related(&self) -> impl Iterator<Item = (&str, &dyn RecordedError)> {
        self.related
            .iter()
            .map(|(role, error)| (role.as_str(), error.as_ref()))
    }
}

#[cfg(not(verus_keep_ghost))]
impl RecordedError for Failure {
    // verus-boundary b501a5f54a456eb3f65a005c5bf794d0fca0affed644de302243c85165e34cc8 Calls each erased error owner to obtain the nodes supplied to with_causes.
    fn error_node(&self) -> ErrorNode {
        let node = self.node.clone();
        let source = self
            .source
            .as_ref()
            .map(|source| Box::new(source.error_node()));
        let related = self
            .related
            .iter()
            .map(|(role, error)| RelatedError::new(role.clone(), error.error_node()))
            .collect();
        node.with_causes(source, related)
    }
}

#[cfg(not(verus_keep_ghost))]
impl fmt::Display for Failure {
    // verus-boundary d342168fed9842f7e8eb0edf35df9b318cb45318c31b8bdcca87f66a28e74d0b Writes the owned domain message through the supplied Rust formatter.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.node.message)
    }
}

#[cfg(not(verus_keep_ghost))]
impl StdError for Failure {
    // verus-boundary 87976c023bcc4b648f02c2fbee76ef5dc6b1e571569c7753a5aa2b92c2126408 Borrows the boxed cause as a std::error::Error trait object.
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        self.source
            .as_ref()
            .map(|source| source.as_ref() as &dyn StdError)
    }
}

/// A received record remains a typed cause; importing it adds no claim of local execution.
#[cfg(not(verus_keep_ghost))]
#[derive(Debug)]
pub struct ReceivedError {
    node: ErrorNode,
    source: Option<Box<ReceivedError>>,
}

#[cfg(not(verus_keep_ghost))]
impl From<ErrorRecord> for ReceivedError {
    // verus-boundary ec913268d6fd8ded017edbc1556374119f32429566d03fec01213f29b47314cb Imports the decoded wire node into the native error chain.
    fn from(record: ErrorRecord) -> Self {
        Self::from_node(record.error)
    }
}

#[cfg(not(verus_keep_ghost))]
impl ReceivedError {
    // verus-boundary a63843fcd50da2930c9aa9eb593bfd6b459c59833bfcefdc70cdd03a50c45acf Builds the native boxed source chain from each verified detach_source result.
    fn from_node(node: ErrorNode) -> Self {
        let (node, source) = node.detach_source();
        let source = source.map(|source| Box::new(Self::from_node(*source)));
        Self { node, source }
    }
}

#[cfg(not(verus_keep_ghost))]
impl fmt::Display for ReceivedError {
    // verus-boundary d342168fed9842f7e8eb0edf35df9b318cb45318c31b8bdcca87f66a28e74d0b Writes the received message to the caller's fmt::Formatter.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.node.message)
    }
}

#[cfg(not(verus_keep_ghost))]
impl StdError for ReceivedError {
    // verus-boundary 87976c023bcc4b648f02c2fbee76ef5dc6b1e571569c7753a5aa2b92c2126408 Exposes the received boxed cause through std::error::Error.
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        self.source
            .as_ref()
            .map(|source| source.as_ref() as &dyn StdError)
    }
}

#[cfg(not(verus_keep_ghost))]
impl RecordedError for ReceivedError {
    // verus-boundary ff159a9acf9bc807d855637728d1b34694f4a6bf340d11f16674b21e68359491 Reassembles the decoded trait chain through with_source for wire transport.
    fn error_node(&self) -> ErrorNode {
        let node = self.node.clone();
        let source = self
            .source
            .as_ref()
            .map(|source| Box::new(source.error_node()));
        node.with_source(source)
    }
}
