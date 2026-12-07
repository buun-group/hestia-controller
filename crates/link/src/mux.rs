//! The streams inside one app's Noise session. The app opens a stream for each HTTP connection it makes to the
//! daemon (an API call, a terminal), so one gateway socket carries them all. Each frame is the stream's number, what
//! the frame does, and its bytes, and it fits one Noise message.

use crate::noise::MAX_PLAIN;

/// Bytes of a frame's header: the stream (4, big-endian) and the kind (1).
const HEADER: usize = 5;
/// The most data one frame carries.
pub const MAX_DATA: usize = MAX_PLAIN - HEADER;

/// What a frame does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The app opens the stream.
    Open,
    /// Bytes on the stream.
    Data,
    /// The sender is done with the stream.
    Close,
}

impl Kind {
    const fn byte(self) -> u8 {
        match self {
            Self::Open => 0,
            Self::Data => 1,
            Self::Close => 2,
        }
    }

    const fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Self::Open),
            1 => Some(Self::Data),
            2 => Some(Self::Close),
            _ => None,
        }
    }
}

/// One frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// The stream it belongs to.
    pub stream: u32,
    /// What it does.
    pub kind: Kind,
    /// Its bytes; empty for open and close.
    pub data: Vec<u8>,
}

impl Frame {
    /// The frame's bytes, for one Noise message.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(HEADER + self.data.len());
        bytes.extend_from_slice(&self.stream.to_be_bytes());
        bytes.push(self.kind.byte());
        bytes.extend_from_slice(&self.data);
        bytes
    }

    /// The frame `bytes` spell, or none when they are not one.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let stream = u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?);
        let kind = Kind::from_byte(*bytes.get(4)?)?;
        Some(Self { stream, kind, data: bytes.get(HEADER..)?.to_vec() })
    }
}

#[cfg(test)]
mod tests {
    use super::{Frame, Kind};

    #[test]
    fn a_frame_reads_back() {
        let frame = Frame { stream: 7, kind: Kind::Data, data: b"HTTP/1.1 200 OK".to_vec() };
        assert_eq!(Frame::decode(&frame.encode()), Some(frame));
        assert_eq!(Frame::decode(&[0, 0, 0, 1, 9]), None);
        assert_eq!(Frame::decode(&[0, 0]), None);
    }
}
