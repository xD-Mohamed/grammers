// Copyright 2020 - developers of the `grammers` project.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// https://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or https://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

//! Sans-IO state that a connection needs to hold.

use std::io;

use tracing::{debug, trace};

use crate::DequeBuffer;
use crate::authentication::Finished;
use crate::mtp::{self, Deserialization, DeserializeError, Encrypted, Mtp, Plain};
use crate::transport::Transport;
use crate::{MsgId, transport};

/// Maximum buffered bytes for one incoming transport packet (including its framing).
pub const MAXIMUM_DATA: usize = (1024 * 1024) + (8 * 1024);
/// Leading room for headers prepended by the protocol and transport.
pub const LEADING_BUFFER_SPACE: usize = mtp::MAX_TRANSPORT_HEADER_LEN
    + mtp::ENCRYPTED_PACKET_HEADER_LEN
    + mtp::PLAIN_PACKET_HEADER_LEN
    + mtp::MESSAGE_CONTAINER_HEADER_LEN;

/// Decode a complete transport packet from the start of `bytes`.
/// Returns bytes consumed and protocol results, or `None` for a partial frame.
/// Keep the partial bytes when appending subsequent reads, including any
/// in-place transformations made by a stateful transport.
pub fn unpack_packet<T: Transport, M: Mtp>(
    transport: &mut T,
    mtp: &mut M,
    bytes: &mut [u8],
) -> Result<Option<(usize, Vec<Deserialization>)>, DeserializeError> {
    let offset = match transport.unpack(bytes) {
        Ok(offset) => offset,
        Err(transport::Error::MissingBytes) => return Ok(None),
        Err(error) => return Err(DeserializeError::Transport(error)),
    };
    let consumed = offset.next_offset;
    let payload = bytes
        .get_mut(..consumed)
        .filter(|frame| !frame.is_empty())
        .and_then(|frame| frame.get_mut(offset.data_range))
        .ok_or(DeserializeError::InvalidEnvelope {
            reason: "invalid transport offsets",
        })?;
    debug!("deserializing valid transport packet...");
    Ok(Some((consumed, mtp.deserialize(payload)?)))
}

/// Glues together the transport and MTP state, and coordinates them to manage
/// the I/O buffers to send packed requests and iterate unpacked responses.
pub struct State<T: Transport, M: Mtp> {
    /// Transport framing negotiated for this connection.
    pub transport: T,
    /// MTProto session carried by the transport.
    pub mtp: M,
    read_buffer: Vec<u8>,
    read_head: usize,
    read_tail: usize,
    write_buffer: DequeBuffer<u8>,
    write_head: usize,
    write_ready: bool,
}

impl<T: Transport, M: Mtp> State<T, M> {
    /// Creates state with small buffers which grow as needed.
    pub fn new(transport: T, mtp: M) -> Self {
        Self {
            transport,
            mtp,
            read_buffer: vec![0; 1024],
            read_head: 0,
            read_tail: 0,
            write_buffer: DequeBuffer::with_capacity(1024, LEADING_BUFFER_SPACE),
            write_head: 0,
            write_ready: false,
        }
    }

    /// Returns `true` if requests can be buffered for sending.
    pub fn can_buffer_requests(&self) -> bool {
        !self.write_ready
    }

    /// Buffer a request's body to be sent.
    ///
    /// If the request can fit, its assigned message identifier is returned.
    ///
    /// Buffering will fail if not [`Self::can_buffer_requests`].
    pub fn buffer_request(&mut self, body: &[u8]) -> Option<MsgId> {
        if self.write_ready {
            return None;
        }

        self.mtp.push(&mut self.write_buffer, body)
    }

    /// Pack the outgoing buffer to make it ready for sending over the network.
    ///
    /// This should be done after having [`Self::buffer_request`] with as many
    /// requests as could fit, although a sendable buffer may be produced even
    /// if no user requests were buffered.
    ///
    /// Packing can only be done if [`Self::can_buffer_requests`].
    pub fn pack_outgoing_buffer(&mut self) -> Option<MsgId> {
        if self.write_ready {
            return None;
        }
        if let Some(container_msg_id) = self.mtp.finalize(&mut self.write_buffer) {
            self.transport.pack(&mut self.write_buffer);
            self.write_ready = true;
            Some(container_msg_id)
        } else {
            None
        }
    }

    /// Return a reference to the writable part of the read buffer for
    /// receiving, and the readable part of the write buffer for sending.
    ///
    /// If there is nothing to send, the write buffer will be zero sized.
    pub fn io_buffers(&mut self) -> (&mut [u8], &[u8]) {
        (
            &mut self.read_buffer[self.read_tail..],
            if self.write_ready {
                &self.write_buffer[self.write_head..]
            } else {
                &self.write_buffer[..0]
            },
        )
    }

    /// Mark `n` received bytes as being ready to be processed by
    /// [`Self::unpack_next`].
    ///
    /// Reading zero bytes from the network signals that the
    /// connection was reset. Error state is returned in that case.
    pub fn handle_net_read(&mut self, n: usize) -> Result<(), io::Error> {
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionReset,
                "read 0 bytes",
            ));
        }

        if n > self.read_buffer.len() - self.read_tail {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "read exceeds offered space",
            ));
        }
        self.read_tail += n;
        trace!("read {} bytes from the network", n);
        trace!("trying to unpack buffer of {} bytes...", self.read_tail);
        Ok(())
    }

    /// Marks a previously checked write as flushed and reports whether the frame is complete.
    ///
    /// # Panics
    ///
    /// Panics if the progress is invalid. Pass raw socket write counts to
    /// [`Self::try_handle_net_write`] to receive I/O errors instead.
    pub fn handle_net_write(&mut self, n: usize) -> bool {
        self.try_handle_net_write(n)
            .expect("invalid network write progress")
    }

    /// Advances the pending frame after a socket write. A zero-byte write to
    /// a nonempty frame returns [`io::ErrorKind::WriteZero`] and ends the connection.
    pub fn try_handle_net_write(&mut self, n: usize) -> io::Result<bool> {
        let remaining = if self.write_ready {
            self.write_buffer.len() - self.write_head
        } else {
            0
        };
        if n > remaining {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "write exceeds offered bytes",
            ));
        }
        if n == 0 {
            return if remaining == 0 {
                Ok(self.write_buffer.is_empty())
            } else {
                Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "write made no progress",
                ))
            };
        }
        self.write_head += n;
        trace!(
            "written {} bytes to the network ({}/{})",
            n,
            self.write_head,
            self.write_buffer.len()
        );
        if self.write_head != self.write_buffer.len() {
            return Ok(false);
        }

        self.write_buffer.clear();
        self.write_head = 0;
        self.write_ready = false;
        self.mtp.on_packet_sent(std::time::Instant::now());
        Ok(true)
    }

    /// Unpack the next packet from the read buffer.
    ///
    /// If there is not enough data to unpack anything, `None` is returned.
    ///
    /// Call in a loop until `None` is returned after each read. Errors end the connection.
    pub fn unpack_next(&mut self) -> Option<Result<Vec<Deserialization>, DeserializeError>> {
        if self.read_head != self.read_tail {
            match unpack_packet(
                &mut self.transport,
                &mut self.mtp,
                &mut self.read_buffer[self.read_head..self.read_tail],
            ) {
                Ok(Some((consumed, results))) => {
                    self.read_head += consumed;
                    return Some(Ok(results));
                }
                Ok(None) => {}
                Err(error) => return Some(Err(error)),
            }
        }

        self.read_buffer
            .copy_within(self.read_head..self.read_tail, 0);

        self.read_tail -= self.read_head;
        self.read_head = 0;
        if self.read_tail == self.read_buffer.len() {
            if self.read_tail == MAXIMUM_DATA {
                return Some(Err(DeserializeError::ResourceLimit {
                    resource: "transport packet",
                }));
            }
            let next = (self.read_tail * 2).min(MAXIMUM_DATA);
            self.read_buffer.reserve_exact(next - self.read_tail);
            self.read_buffer.resize(next, 0);
        }
        None
    }
}

impl<T: Transport> State<T, Plain> {
    /// Convert Plain state into Encrypted with the final authentication step.
    pub fn into_encrypted(self, auth: Finished) -> State<T, Encrypted> {
        self.try_into_encrypted(auth)
            .expect("failed to generate a secure session_id")
    }

    /// Switches protocols, returning an error if session entropy is unavailable.
    pub fn try_into_encrypted(
        self,
        auth: Finished,
    ) -> Result<State<T, Encrypted>, getrandom::Error> {
        Ok(State {
            transport: self.transport,
            mtp: mtp::Encrypted::build()
                .time_offset(auth.time_offset)
                .first_salt(auth.first_salt)
                .try_finish(auth.auth_key)?,
            read_buffer: self.read_buffer,
            read_head: self.read_head,
            read_tail: self.read_tail,
            write_buffer: self.write_buffer,
            write_head: self.write_head,
            write_ready: self.write_ready,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::Intermediate;

    #[test]
    fn partial_writes_preserve_the_pending_frame() {
        let mut state = State::new(Intermediate::new(), Plain::new());
        assert!(state.buffer_request(&[1, 2, 3]).is_none());
        assert_eq!(state.buffer_request(&[1; 4]), Some(MsgId(0)));
        assert!(state.io_buffers().1.is_empty());
        assert_eq!(state.pack_outgoing_buffer(), Some(MsgId(0)));
        let frame = state.io_buffers().1.to_vec();
        assert_eq!(
            state.try_handle_net_write(0).unwrap_err().kind(),
            io::ErrorKind::WriteZero
        );
        assert_eq!(
            state
                .try_handle_net_write(frame.len() + 1)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
        assert_eq!(&frame[..4], &[0xee; 4]);
        assert!(!state.handle_net_write(3));
        assert_eq!(state.io_buffers().1, &frame[3..]);
        assert!(state.buffer_request(&[2; 4]).is_none());
        assert!(state.pack_outgoing_buffer().is_none());
        assert!(state.handle_net_write(frame.len() - 3));
        assert!(state.can_buffer_requests());
        assert!(state.io_buffers().1.is_empty());
    }

    fn reply(body: &[u8]) -> Vec<u8> {
        let mut wire = Vec::new();
        wire.extend_from_slice(&(20 + body.len() as i32).to_le_bytes());
        wire.extend_from_slice(&0i64.to_le_bytes());
        wire.extend_from_slice(&5i64.to_le_bytes());
        wire.extend_from_slice(&(body.len() as i32).to_le_bytes());
        wire.extend_from_slice(body);
        wire
    }

    #[test]
    fn fragmented_and_coalesced_replies_are_decoded_in_order() {
        let body = vec![5; 2048];
        let mut wire = reply(&body);
        wire.extend_from_slice(&reply(&[8; 4]));
        let mut remaining = wire.as_slice();
        let mut state = State::new(Intermediate::new(), Plain::new());
        let mut decoded = Vec::new();
        while !remaining.is_empty() {
            let read = state.io_buffers().0;
            let n = remaining.len().min(read.len());
            assert_ne!(n, 0);
            read[..n].copy_from_slice(&remaining[..n]);
            remaining = &remaining[n..];
            state.handle_net_read(n).unwrap();
            while let Some(result) = state.unpack_next() {
                for item in result.unwrap() {
                    let Deserialization::RpcResult(rpc) = item else {
                        panic!("expected RPC result")
                    };
                    decoded.push(rpc.body);
                }
            }
        }
        assert_eq!(decoded, [body, vec![8; 4]]);
        assert_eq!(
            state.handle_net_read(0).unwrap_err().kind(),
            io::ErrorKind::ConnectionReset
        );
        assert_eq!(
            state.handle_net_read(usize::MAX).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn incomplete_frame_at_the_receive_limit_returns_an_error() {
        let mut state = State::new(Intermediate::new(), Plain::new());
        state.read_buffer.resize(MAXIMUM_DATA, 0);
        state.read_buffer[..4].copy_from_slice(&i32::MAX.to_le_bytes());
        state.handle_net_read(MAXIMUM_DATA).unwrap();
        assert!(matches!(
            state.unpack_next(),
            Some(Err(DeserializeError::ResourceLimit { .. }))
        ));
    }
}
