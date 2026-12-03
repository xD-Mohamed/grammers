// Copyright 2020 - developers of the `grammers` project.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// https://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or https://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

use std::{fmt, io, sync::Arc};

use grammers_mtproto::{authentication, mtp, transport};
use grammers_tl_types as tl;

/// This error occurs when reading from the network fails.
#[derive(Debug)]
pub enum ReadError {
    /// Original connection error shared with all affected invocations.
    Shared(Arc<ReadError>),
    /// Standard I/O error.
    Io(io::Error),
    /// Error propagated from the underlying [`transport`].
    Transport(transport::Error),
    /// Error propagated from attempting to deserialize an invalid [`tl::Deserializable`].
    Deserialize(mtp::DeserializeError),
}

impl std::error::Error for ReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Shared(error) => Some(error.as_ref()),
            Self::Io(error) => Some(error),
            Self::Transport(error) => Some(error),
            Self::Deserialize(error) => Some(error),
        }
    }
}

impl ReadError {
    /// The original framing error, including an explicit server status.
    pub fn transport_error(&self) -> Option<&transport::Error> {
        match self {
            Self::Shared(error) => error.transport_error(),
            Self::Transport(error) => Some(error),
            _ => None,
        }
    }

    /// The original I/O error, when the connection failed at the socket layer.
    pub fn io_error(&self) -> Option<&io::Error> {
        match self {
            Self::Shared(error) => error.io_error(),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl Clone for ReadError {
    fn clone(&self) -> Self {
        match self {
            Self::Shared(error) => Self::Shared(Arc::clone(error)),
            Self::Io(e) => Self::Io(
                e.raw_os_error()
                    .map(io::Error::from_raw_os_error)
                    .unwrap_or_else(|| io::Error::new(e.kind(), e.to_string())),
            ),
            Self::Transport(e) => Self::Transport(e.clone()),
            Self::Deserialize(e) => Self::Deserialize(e.clone()),
        }
    }
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shared(error) => error.fmt(f),
            Self::Io(err) => write!(f, "read error, IO failed: {err}"),
            Self::Transport(err) => write!(f, "read error, transport-level: {err}"),
            Self::Deserialize(err) => write!(f, "read error, bad response: {err}"),
        }
    }
}

impl From<io::Error> for ReadError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<transport::Error> for ReadError {
    fn from(error: transport::Error) -> Self {
        Self::Transport(error)
    }
}

impl From<mtp::DeserializeError> for ReadError {
    fn from(error: mtp::DeserializeError) -> Self {
        match error {
            mtp::DeserializeError::Transport(error) => Self::Transport(error),
            error => Self::Deserialize(error),
        }
    }
}

impl From<tl::deserialize::Error> for ReadError {
    fn from(error: tl::deserialize::Error) -> Self {
        Self::Deserialize(error.into())
    }
}

/// The error type reported by the server when a request is misused.
///
/// These are returned when Telegram respond to an RPC with [`tl::types::RpcError`].
#[derive(Clone, Debug, PartialEq)]
pub struct RpcError {
    /// A numerical value similar to [HTTP response status codes](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Status).
    pub code: i32,

    /// The ASCII error name, normally in screaming snake case.
    ///
    /// Digit words are removed from the name and put in the [`RpcError::value`] instead.
    /// ```
    /// use grammers_mtsender::RpcError;
    /// let rpc_error = RpcError::from(grammers_tl_types::types::RpcError {
    ///         error_code: 500, error_message: "INTERDC_2_CALL_ERROR".into() });
    /// assert_eq!(rpc_error.name, "INTERDC_CALL_ERROR");
    /// assert_eq!(rpc_error.value, Some(2));
    /// ```
    pub name: String,

    /// If the error contained an additional integer value, it will be present here and removed from the [`RpcError::name`].
    /// ```
    /// use grammers_mtsender::RpcError;
    /// let rpc_error = RpcError::from(grammers_tl_types::types::RpcError {
    ///         error_code: 420, error_message: "FLOOD_WAIT_31".into() });
    /// assert_eq!(rpc_error.name, "FLOOD_WAIT");
    /// assert_eq!(rpc_error.value, Some(31));
    /// ```
    pub value: Option<u32>,

    /// The constructor identifier of the request that triggered this error.
    /// Won't be present if the error was artificially constructed.
    pub caused_by: Option<u32>,
}

impl std::error::Error for RpcError {}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rpc error {}: {}", self.code, self.name)?;
        if let Some(caused_by) = self.caused_by {
            write!(f, " caused by {}", tl::name_for_id(caused_by))?;
        }
        if let Some(value) = self.value {
            write!(f, " (value: {value})")?;
        }
        Ok(())
    }
}

impl From<tl::types::RpcError> for RpcError {
    fn from(error: tl::types::RpcError) -> Self {
        // Extract the numeric value in the error, if any
        if let Some((value, parsed_value)) = error
            .error_message
            .split(|c: char| !c.is_ascii_digit())
            .flat_map(|value| {
                value
                    .parse::<u32>()
                    .map(|parsed_value| (value, parsed_value))
            })
            .next()
        {
            let mut to_remove = String::with_capacity(1 + value.len());
            to_remove.push('_');
            to_remove.push_str(value);
            Self {
                code: error.error_code,
                name: error.error_message.replace(&to_remove, ""),
                value: Some(parsed_value),
                caused_by: None,
            }
        } else {
            Self {
                code: error.error_code,
                name: error.error_message.clone(),
                value: None,
                caused_by: None,
            }
        }
    }
}

impl RpcError {
    /// Matches on the name of the RPC error (case-sensitive).
    ///
    /// Useful in `match` arm guards. A single trailing or leading asterisk (`'*'`) is allowed,
    /// and will instead check if the error name starts (or ends with) the input parameter.
    ///
    /// # Examples
    ///
    /// ```
    /// # let request_result = Result::<(), _>::Err(grammers_mtsender::RpcError {
    /// #     code: 400, name: "PHONE_CODE_INVALID".to_string(), value: None, caused_by: None });
    /// #
    /// match request_result {
    ///     Err(rpc_err) if rpc_err.is("SESSION_PASSWORD_NEEDED") => panic!(),
    ///     Err(rpc_err) if rpc_err.is("PHONE_CODE_*") => {},
    ///     _ => panic!()
    /// }
    /// ```
    pub fn is(&self, rpc_error: &str) -> bool {
        if let Some(rpc_error) = rpc_error.strip_suffix('*') {
            self.name.starts_with(rpc_error)
        } else if let Some(rpc_error) = rpc_error.strip_prefix('*') {
            self.name.ends_with(rpc_error)
        } else {
            self.name == rpc_error
        }
    }

    /// Attaches the [`tl::Identifiable::CONSTRUCTOR_ID`] of the
    /// request that caused this error to the error information.
    pub fn with_caused_by(mut self, constructor_id: u32) -> Self {
        self.caused_by = Some(constructor_id);
        self
    }
}

/// This error occurs when a Remote Procedure call was unsuccessful.
#[derive(Debug)]
pub enum InvocationError {
    /// A definitive protocol rejection, including an exhausted resend budget.
    BadMessage { code: i32, retries: u8 },
    /// One initialization failure shared by all callers waiting for that DC.
    Shared(Arc<InvocationError>),
    /// A connection failed. The original error is retained for inspection.
    /// `may_have_been_sent` includes partially written encrypted packets: no
    /// automatic replay is safe in that case without application knowledge.
    Read {
        error: Arc<ReadError>,
        may_have_been_sent: bool,
    },
    /// Error propagated from the session.
    ///
    /// Most commonly, the session is accessed on each request to query the current
    /// datacenter, and whenever peers are encountered as those need to be persisted.
    ///
    /// The concrete error type is erased as that depends on the session storage used.
    Session(Box<dyn std::error::Error + Send + Sync>),

    /// The request invocation failed because it was invalid or the server
    /// could not process it successfully. Negative codes are conservatively
    /// classified as uncertain delivery: the request may have taken effect.
    /// Retrying requires application knowledge of the operation.
    Rpc(RpcError),

    /// Legacy I/O error without an explicit request-delivery marker.
    ///
    /// [`crate::AutoSleep`] retries its documented connection-error kinds even
    /// though this variant alone cannot establish whether a request was sent.
    /// Producers should use [`Self::Read`] with `may_have_been_sent: true` for
    /// failures after possible delivery, to prevent unsafe automatic replay.
    Io(io::Error),

    /// Error propagated from attempting to deserialize an invalid [`tl::Deserializable`].
    ///
    /// This occurs somewhat frequently when misusing a single session more than once at a time.
    /// Otherwise it might happen on bleeding-edge layers that have not had time to settle yet.
    Deserialize(mtp::DeserializeError),

    /// Error propagated from the underlying [`transport`].
    ///
    /// The most common variant is [`transport::Error::BadStatus`], which can occur when
    /// there's no valid Authorization Key (404) or too many connections have been made (429).
    Transport(transport::Error),

    /// The request was cancelled or dropped, and the results won't arrive.
    /// This may mean that the [`crate::SenderPoolRunner`] is no longer running.
    ///
    /// Higher level APIs may choose to use this variant when a request cannot
    /// even be sent in the first place (for example, when a peer reference is missing).
    ///
    /// The error contains the reason as a string. The contents of this string should
    /// not be matched on, and only exists to help debug why the request was dropped.
    Dropped(&'static str),

    /// The request was invoked in a datacenter that does not exist or is not known by the session.
    InvalidDc,

    /// The request caused the sender to connect to a new datacenter to be performed,
    /// but the Authorization Key generation process failed.
    Authentication(authentication::Error),
}

impl std::error::Error for InvocationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Shared(error) => Some(error.as_ref()),
            Self::Read { error, .. } => Some(error.as_ref()),
            Self::Session(e) => Some(e.as_ref()),
            Self::Rpc(e) => Some(e),
            Self::Io(e) => Some(e),
            Self::Deserialize(e) => Some(e),
            Self::Transport(e) => Some(e),
            Self::Authentication(e) => Some(e),
            Self::Dropped(_) | Self::InvalidDc | Self::BadMessage { .. } => None,
        }
    }
}

/// Stable, credential-free error classification. Categories do not imply that
/// retrying a request is safe: an accepted request may have already taken effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InvocationErrorCategory {
    /// Local admission limit was reached.
    Overloaded,
    /// The runner or response channel is closed.
    Closed,
    /// Network I/O failed, possibly after a request was sent.
    Network,
    /// Transport, encoding or protocol validation failed.
    Protocol,
    /// Local session storage failed.
    Session,
    /// Authentication or authorization is required or invalid.
    Authentication,
    /// The account lacks permission.
    Permission,
    /// Invalid request arguments or unknown datacenter.
    InvalidRequest,
    /// A server-side failure was reported.
    Server,
    /// A failure does not establish whether the operation took effect.
    /// In particular, unknown negative RPC codes are treated conservatively.
    UncertainDelivery,
    /// An explicit timed flood or slow mode rejection.
    FloodWait,
    /// Another RPC rejection, including migration instructions.
    Rpc,
}

impl fmt::Display for InvocationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadMessage { code, retries } => write!(
                f,
                "MTProto rejected message with code {code} after {retries} retries"
            ),
            Self::Shared(error) => error.fmt(f),
            Self::Read {
                error,
                may_have_been_sent,
            } => write!(
                f,
                "request error (delivery uncertain: {may_have_been_sent}): {error}"
            ),
            Self::Session(_) => write!(f, "session error"),
            Self::Rpc(err) => write!(f, "request error: {err}"),
            Self::Io(err) => write!(f, "request error: {err}"),
            Self::Deserialize(err) => write!(f, "request error: {err}"),
            Self::Transport(err) => write!(f, "request error: {err}"),
            Self::Dropped(err) => write!(f, "request error: dropped: {err}"),
            Self::InvalidDc => write!(f, "request error: invalid dc"),
            Self::Authentication(err) => write!(f, "request error: {err}"),
        }
    }
}

impl From<Box<dyn std::error::Error + Send + Sync>> for InvocationError {
    fn from(error: Box<dyn std::error::Error + Send + Sync>) -> Self {
        Self::Session(error)
    }
}

impl From<ReadError> for InvocationError {
    fn from(error: ReadError) -> Self {
        match error {
            ReadError::Shared(error) => Self::Read {
                error,
                may_have_been_sent: true,
            },
            ReadError::Io(error) => Self::from(error),
            ReadError::Transport(error) => Self::from(error),
            ReadError::Deserialize(error) => Self::from(error),
        }
    }
}

impl From<mtp::DeserializeError> for InvocationError {
    fn from(error: mtp::DeserializeError) -> Self {
        match error {
            mtp::DeserializeError::Transport(error) => Self::Transport(error),
            error => Self::Deserialize(error),
        }
    }
}

impl From<transport::Error> for InvocationError {
    fn from(error: transport::Error) -> Self {
        Self::Transport(error)
    }
}

impl From<tl::deserialize::Error> for InvocationError {
    fn from(error: tl::deserialize::Error) -> Self {
        Self::Deserialize(error.into())
    }
}

impl From<io::Error> for InvocationError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<authentication::Error> for InvocationError {
    fn from(error: authentication::Error) -> Self {
        Self::Authentication(error)
    }
}

impl InvocationError {
    pub(crate) fn for_unframed_request(self) -> Self {
        // A handshake may have written bytes, but requests waiting for that
        // handshake were never framed on the connection.
        match self.root_cause() {
            Self::Read { error, .. } => Self::Read {
                error: Arc::clone(error),
                may_have_been_sent: false,
            },
            _ => self,
        }
    }
    /// Inspect transport rejection through shared and delivery-aware errors.
    pub fn transport_error(&self) -> Option<&transport::Error> {
        match self.root_cause() {
            Self::Read { error, .. } => error.transport_error(),
            Self::Transport(error) => Some(error),
            _ => None,
        }
    }

    /// Inspect the original failure after single-flight initialization.
    pub fn root_cause(&self) -> &Self {
        match self {
            Self::Shared(error) => error.root_cause(),
            _ => self,
        }
    }

    /// Classify without formatting or discarding the original error.
    pub fn category(&self) -> InvocationErrorCategory {
        use InvocationErrorCategory as C;
        match self {
            Self::BadMessage { .. } => C::Protocol,
            Self::Shared(error) => error.category(),
            Self::Read { error, .. } => match error.io_error().map(io::Error::kind) {
                Some(io::ErrorKind::InvalidData) | None => C::Protocol,
                Some(io::ErrorKind::InvalidInput) => C::InvalidRequest,
                Some(io::ErrorKind::WouldBlock) => C::Overloaded,
                Some(_) => C::Network,
            },
            Self::Session(_) => C::Session,
            Self::Dropped(_) => C::Closed,
            Self::InvalidDc => C::InvalidRequest,
            Self::Authentication(_) => C::Authentication,
            Self::Deserialize(_) | Self::Transport(_) => C::Protocol,
            Self::Io(e) => match e.kind() {
                io::ErrorKind::WouldBlock => C::Overloaded,
                io::ErrorKind::InvalidInput => C::InvalidRequest,
                io::ErrorKind::InvalidData => C::Protocol,
                _ => C::Network,
            },
            Self::Rpc(e) if e.code < 0 => C::UncertainDelivery,
            Self::Rpc(_) if self.is_flood_wait() => C::FloodWait,
            Self::Rpc(e) => match e.code {
                401 => C::Authentication,
                403 => C::Permission,
                400 | 404 => C::InvalidRequest,
                500.. => C::Server,
                _ => C::Rpc,
            },
        }
    }

    /// The server's explicit flood/slow mode wait, never an inferred I/O retry.
    pub fn retry_after(&self) -> Option<std::time::Duration> {
        match self.root_cause() {
            Self::Rpc(e)
                if e.code >= 0
                    && matches!(
                        e.name.as_str(),
                        "FLOOD_WAIT"
                            | "FLOOD_PREMIUM_WAIT"
                            | "SLOWMODE_WAIT"
                            | "FLOOD_TEST_PHONE_WAIT"
                    ) =>
            {
                e.value
                    .map(|n| std::time::Duration::from_secs(u64::from(n)))
            }
            _ => None,
        }
    }

    /// Whether an explicit timed flood or slow mode rejection was returned.
    pub fn is_flood_wait(&self) -> bool {
        self.retry_after().is_some()
    }

    /// Matches on the name of the RPC error (case-sensitive).
    ///
    /// Useful in `match` arm guards. A single trailing or leading asterisk (`'*'`) is allowed,
    /// and will instead check if the error name starts (or ends with) the input parameter.
    ///
    /// If the error is not a RPC error, returns `false`.
    ///
    /// # Examples
    ///
    /// ```
    /// # let request_result = Result::<(), _>::Err(grammers_mtsender::InvocationError::Rpc(
    /// #     grammers_mtsender::RpcError { code: 400, name: "PHONE_CODE_INVALID".to_string(), value: None, caused_by: None }));
    /// #
    /// match request_result {
    ///     Err(err) if err.is("SESSION_PASSWORD_NEEDED") => panic!(),
    ///     Err(err) if err.is("PHONE_CODE_*") => {},
    ///     _ => panic!()
    /// }
    /// ```
    #[inline]
    pub fn is(&self, rpc_error: &str) -> bool {
        match self.root_cause() {
            Self::Rpc(rpc) => rpc.is(rpc_error),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unframed_setup_errors_preserve_source_and_correct_certainty() {
        let source = Arc::new(ReadError::Io(io::ErrorKind::ConnectionReset.into()));
        let error = InvocationError::Shared(Arc::new(InvocationError::Read {
            error: Arc::clone(&source),
            may_have_been_sent: true,
        }));
        let converted = error.for_unframed_request();
        assert!(
            matches!(converted, InvocationError::Read { error, may_have_been_sent: false } if Arc::ptr_eq(&error, &source))
        );
        assert_eq!(
            InvocationError::Read {
                error: Arc::new(ReadError::Io(io::ErrorKind::InvalidData.into())),
                may_have_been_sent: true
            }
            .category(),
            InvocationErrorCategory::Protocol
        );
    }

    #[test]
    fn categories_and_wait_delays_are_typed() {
        let flood = InvocationError::Rpc(RpcError {
            code: 420,
            name: "FLOOD_WAIT".into(),
            value: Some(17),
            caused_by: None,
        });
        assert_eq!(flood.category(), InvocationErrorCategory::FloodWait);
        assert_eq!(
            flood.retry_after(),
            Some(std::time::Duration::from_secs(17))
        );
        assert!(flood.is_flood_wait());
        let migrate = InvocationError::Rpc(RpcError {
            code: 303,
            name: "PHONE_MIGRATE".into(),
            value: Some(2),
            caused_by: None,
        });
        assert_eq!(migrate.retry_after(), None);
        assert_eq!(
            InvocationError::Io(io::ErrorKind::WouldBlock.into()).category(),
            InvocationErrorCategory::Overloaded
        );
        assert_eq!(
            InvocationError::Dropped("closed").category(),
            InvocationErrorCategory::Closed
        );
    }

    #[test]
    fn negative_rpc_codes_preserve_uncertain_delivery_without_default_replay() {
        use crate::{AutoSleep, RetryContext, RetryPolicy};
        for (code, name) in [-503, i32::MIN]
            .into_iter()
            .flat_map(|code| ["UNKNOWN_SERVER_FAILURE", "FLOOD_WAIT"].map(|name| (code, name)))
        {
            let error = InvocationError::Shared(Arc::new(InvocationError::Rpc(RpcError {
                code,
                name: name.into(),
                value: Some(10),
                caused_by: None,
            })));
            assert_eq!(error.category(), InvocationErrorCategory::UncertainDelivery);
            assert_eq!(error.retry_after(), None);
            assert!(!error.is_flood_wait());
            assert!(matches!(error.root_cause(), InvocationError::Rpc(rpc) if rpc.code == code));
            assert!(
                AutoSleep::default()
                    .should_retry(&RetryContext {
                        error,
                        fail_count: std::num::NonZeroU32::MIN,
                        slept_so_far: std::time::Duration::ZERO,
                    })
                    .is_break()
            );
        }
    }

    #[test]
    fn check_rpc_error_parsing() {
        assert_eq!(
            RpcError::from(tl::types::RpcError {
                error_code: 400,
                error_message: "CHAT_INVALID".into(),
            }),
            RpcError {
                code: 400,
                name: "CHAT_INVALID".into(),
                value: None,
                caused_by: None,
            }
        );
    }
}
