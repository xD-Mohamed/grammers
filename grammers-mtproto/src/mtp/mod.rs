// Copyright 2020 - developers of the `grammers` project.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// https://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or https://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

//! Implementation of the [Mobile Transport Protocol].
//!
//! This layer is responsible for converting zero or more input
//! requests into outgoing messages, and to process the response.
//!
//! Separate types are used for [`Plain`] and [`Encrypted`] modes for simplicity,
//! since the `Plain` mode hardly requires to process any state and is only used briefly.
//!
//! [Mobile Transport Protocol]: https://core.telegram.org/mtproto/description

mod encrypted;
mod plain;
mod replay;

use std::fmt;

use crypto::DequeBuffer;
pub use encrypted::{
    ENCRYPTED_PACKET_HEADER_LEN, Encrypted, MAX_TRANSPORT_HEADER_LEN, MESSAGE_CONTAINER_HEADER_LEN,
    PLAIN_PACKET_HEADER_LEN,
};
use grammers_crypto as crypto;
use grammers_tl_types as tl;
pub use plain::Plain;

use crate::MsgId;

/// Manual implementation of Telegram's `rpc_result`.
#[derive(Debug)]
pub struct RpcResult {
    /// Message identifier matching that of the outgoing RPC.
    pub msg_id: MsgId,
    /// Unprocessed response body for the associated RPC.
    pub body: Vec<u8>,
}

/// Wrapper around Telegram's `rpc_error`.
#[derive(Debug)]
pub struct RpcResultError {
    /// Message identifier matching that of the outgoing RPC.
    pub msg_id: MsgId,
    /// Raw RPC error in place of a response.
    pub error: tl::types::RpcError,
}

/// Pseudo-wrapper around Telegram's `bad_msg_notification` constructor.
#[derive(Debug)]
pub struct BadMessage {
    /// Message identifier of the outgoing message that caused this notification.
    pub msg_id: MsgId,
    /// Status code of the bad message notification.
    pub code: i32,
}

/// [`DeserializeError`] with the corresponding [`MsgId`] that caused it.
#[derive(Debug)]
pub struct DeserializationFailure {
    /// Message identifier of the outgoing mesasge whose response failed to be deserialized.
    pub msg_id: MsgId,
    /// Additional details about the deserialization failure.
    pub error: DeserializeError,
}

/// Results from the deserialization of a response.
#[derive(Debug)]
pub enum Deserialization {
    /// Copy of an `rpc_result` that contained an `Updates` type.
    ///
    /// It comes just before the [`Deserialization::RpcResult`] it was copied from. Only
    /// a driver that built its [`Encrypted`] with `own_updates_in_results` gets `update`
    /// empty, and reads the update from the body of that result. It is never empty
    /// otherwise.
    OwnUpdate { msg_id: MsgId, update: Vec<u8> },
    /// `Updates` body received passively when it did not match any `mtproto` constructor.
    Update(Vec<u8>),
    /// `rpc_result` for a previously-sent RPC.
    RpcResult(RpcResult),
    /// `rpc_error` for a previously-sent RPC.
    RpcError(RpcResultError),
    /// `bad_msg_notification` for a previously-sent message.
    BadMessage(BadMessage),
    /// Generic deserialization failure of a received message.
    Failure(DeserializationFailure),
}

impl BadMessage {
    /// Human-readable description, adapted from
    /// [Service Messages about Messages](https://core.telegram.org/mtproto/service_messages_about_messages).
    pub fn description(&self) -> &'static str {
        match self.code {
            16 => "msg_id too low",
            17 => "msg_id too high",
            18 => "incorrect two lower order msg_id bits; this is a bug",
            19 => {
                "container msg_id is the same as msg_id of a previously received message; this is a bug"
            }
            20 => "message too old",
            32 => "msg_seqno too low",
            33 => "msg_seqno too high",
            34 => "an even msg_seqno expected; this may be a bug",
            35 => "odd msg_seqno expected; this may be a bug",
            48 => "incorrect server salt",
            64 => "invalid container; this is likely a bug",
            _ => "unknown explanation; please report this issue",
        }
    }

    /// Whether sending the message that caused this error can be retried.
    pub fn retryable(&self) -> bool {
        [16, 17, 48].contains(&self.code)
    }

    /// Whether the entire connection should be restarted.
    pub fn fatal(&self) -> bool {
        !self.retryable() && ![32, 33].contains(&self.code)
    }
}

/// The error type for the deserialization of server messages.
#[derive(Clone, Debug, PartialEq)]
pub enum DeserializeError {
    /// The packet could not be unpacked by the transport.
    Transport(crate::transport::Error),
    /// Authenticated data violates an envelope or service-message invariant.
    InvalidEnvelope { reason: &'static str },

    /// A configurable per-packet decoding resource limit was reached.
    ResourceLimit { resource: &'static str },
    /// The server's Authorization Key did not match our expectations.
    BadAuthKey { got: i64, expected: i64 },

    /// The server's message ID did not match our expectations.
    BadMessageId { got: i64 },

    /// The server's message length was not strictly positive.
    NegativeMessageLength { got: i32 },

    /// The server's message length was past the buffer.
    TooLongMessageLength { got: usize, max_length: usize },

    /// The received buffer is too small to contain a valid response message,
    /// or the response seemed valid at first but trying to deserialize it
    /// proved the buffer to be too small.
    MessageBufferTooSmall,

    /// The server responded with compressed data which we failed to decompress.
    DecompressionFailed,

    /// While deserializing the response types one of them had a constructor
    /// that did not match our expectations. The invalid ID is contained
    /// within this variant.
    UnexpectedConstructor { id: u32 },

    /// Attempting to decrypt the message failed in some way.
    DecryptionError(crypto::Error),
}

impl std::error::Error for DeserializeError {}

impl fmt::Display for DeserializeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Transport(ref error) => error.fmt(f),
            Self::InvalidEnvelope { reason } => write!(f, "invalid MTProto envelope: {reason}"),
            Self::ResourceLimit { resource } => write!(f, "MTProto resource limit: {resource}"),
            Self::BadAuthKey { got, expected } => {
                write!(f, "bad server auth key (got {got}, expected {expected})")
            }
            Self::BadMessageId { got } => write!(f, "bad server message id (got {got})"),
            Self::NegativeMessageLength { got } => {
                write!(f, "bad server message length (got {got})")
            }
            Self::TooLongMessageLength { got, max_length } => write!(
                f,
                "bad server message length (got {got}, when at most it should be {max_length})"
            ),
            Self::MessageBufferTooSmall => write!(
                f,
                "server responded with a payload that's too small to fit a valid message"
            ),
            Self::DecompressionFailed => write!(f, "failed to decompress server's data"),
            Self::UnexpectedConstructor { id } => write!(f, "unexpected constructor: {id:08x}"),
            Self::DecryptionError(ref error) => write!(f, "failed to decrypt message: {error}"),
        }
    }
}

impl From<tl::deserialize::Error> for DeserializeError {
    fn from(error: tl::deserialize::Error) -> Self {
        use tl::deserialize::Error as Err;

        match error {
            Err::UnexpectedEof => DeserializeError::MessageBufferTooSmall,
            Err::DepthLimitExceeded => DeserializeError::ResourceLimit {
                resource: "TL nesting depth",
            },
            Err::UnexpectedConstructor { id } => DeserializeError::UnexpectedConstructor { id },
        }
    }
}

impl From<crypto::Error> for DeserializeError {
    fn from(error: crypto::Error) -> Self {
        Self::DecryptionError(error)
    }
}

/// Resource policies for a single authenticated packet, independent of the
/// outbound packet limit. These are local safeguards, not Telegram guarantees.
#[derive(Clone, Copy, Debug)]
pub struct DecodeLimits {
    /// Maximum output bytes for one gzip member (default 64 MiB).
    pub gzip_output: usize,
    /// Cumulative gzip output bytes across the packet (default 128 MiB).
    pub expanded_bytes: usize,
    /// Maximum nested wrappers, including RPC-result gzip (default 32).
    pub depth: usize,
    /// Maximum processed envelopes and wrappers (default 4096).
    pub work: usize,
}

impl Default for DecodeLimits {
    fn default() -> Self {
        Self {
            gzip_output: 64 * 1024 * 1024,
            expanded_bytes: 128 * 1024 * 1024,
            depth: 32,
            work: 4096,
        }
    }
}

/// The trait used by the [Mobile Transport Protocol] to serialize outgoing
/// messages and deserialize incoming ones into proper responses.
///
/// [Mobile Transport Protocol]: https://core.telegram.org/mtproto/description
pub trait Mtp {
    /// Validate raw request length before queueing. Custom protocols can
    /// override this conservative MTProto limit without changing `push`.
    fn request_is_valid(&self, request: &[u8]) -> bool {
        Encrypted::request_fits(request, true)
    }

    /// Whether keepalive messages are legal in the current protocol phase.
    fn supports_keepalive(&self) -> bool {
        true
    }

    /// Deadline when an idle protocol needs another opportunity to finalize.
    ///
    /// A driver that reads this must call [`Self::on_service_timeout`] once the
    /// deadline has passed. The built-in protocols rely on that from the first
    /// call on: they stop reading the clock themselves each time a message is
    /// built, which a driver that never asks still gets.
    fn service_deadline(&self) -> Option<std::time::Instant> {
        None
    }

    /// Notify the protocol that its service deadline fired. Explicit notification
    /// supports runtimes with virtual time without making the protocol depend on one.
    fn on_service_timeout(&mut self) {}

    /// Tell the protocol when the packet it last finalized was completely written.
    ///
    /// Optional. A driver reads the clock then anyway, and a protocol told the time
    /// can count what it queues next from it (an acknowledgement's delay, for one)
    /// instead of reading the clock again for every message received. The time is
    /// never later than the true one, so nothing waits longer than it would have.
    fn on_packet_sent(&mut self, _at: std::time::Instant) {}

    /// Serializes one request to the input buffer.
    /// The same buffer should be used until `finalize` is called.
    ///
    /// Returns the message ID assigned the request if it was serialized, or `None` if the buffer
    /// is full and cannot hold more requests.
    ///
    /// Validate caller-supplied bodies with [`Self::request_is_valid`] first;
    /// built-in implementations reject invalid bodies by returning `None`.
    fn push(&mut self, buffer: &mut DequeBuffer<u8>, request: &[u8]) -> Option<MsgId>;

    /// Finalizes the buffer of requests.
    ///
    /// Note that even if there are no requests to serialize, the protocol may
    /// produce data that has to be sent after deserializing incoming messages.
    ///
    /// The buffer may remain empty if there are no actions to take.
    ///
    /// When at least one message is serialized, the last generated `MsgId` is returned.
    /// This will either belong to the container (if used) or the last serialized message.
    fn finalize(&mut self, buffer: &mut DequeBuffer<u8>) -> Option<MsgId>;

    /// Deserializes a single incoming message payload into zero or more responses.
    fn deserialize(&mut self, payload: &mut [u8])
    -> Result<Vec<Deserialization>, DeserializeError>;

    /// Return consumed response-list storage for reuse by a later packet.
    /// Implementations may retain its capacity; any remaining entries are dropped.
    /// The default preserves the previous behavior of releasing the allocation.
    fn recycle_deserialization(&mut self, _results: Vec<Deserialization>) {}
}
