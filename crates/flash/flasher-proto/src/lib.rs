//! The USB-boot flasher's protocol (docs/flasher.md), version 2: carried from dev's atlas-flasher-proto (dev 675bd03)
//! for the user's ruling of 2026-11-29 (the flasher with its own controls and debugging), with a raw `read` added
//! (the partition table, the slots and a read-only copy of /data are read through it) and `write` taking raw bytes
//! only (the host decodes the image).
//!
//! The link is a byte stream each way over a vendor bulk interface. Every
//! frame is an 8-byte header, `kind` (`J` JSON, `D` data), three zero bytes
//! and a little-endian `u32` length, then that many bytes. JSON frames carry
//! one [`Request`] or [`Reply`]; data frames carry the image after a
//! `write`, and an empty data frame ends it.
//!
//! USB has no message boundaries of its own: a transfer ends at a short
//! packet. So the sender ends every message with one: Atlas with a short or
//! zero-length packet, and the daemon (whose FunctionFS writes cannot add a
//! ZLP) by padding its JSON with a space so no reply is a whole number of
//! packets ([`json_frame`]).

use serde::{Deserialize, Serialize};

pub const PROTOCOL: u32 = 2;

/// The flasher's USB identity: the board gadget's id (the catalog's `atlas-board-gadget`), told apart from a running
/// board's gadget by its vendor interface [`INTERFACE`]. Its serial is the board serial the boot ROM reported.
pub const VENDOR_ID: u16 = 0x1d6b;
pub const PRODUCT_ID: u16 = 0x0104;
/// The vendor interface's string, and its class.
pub const INTERFACE: &str = "atlas-flasher";
pub const INTERFACE_CLASS: u8 = 0xff;

pub const HEADER_LEN: usize = 8;
/// How the daemon's `hello` reply begins (serde writes the tag first).
pub const HELLO_REPLY_PREFIX: &[u8] = br#"{"type":"hello""#;
/// The largest frame either side sends or accepts.
pub const MAX_FRAME: usize = 1 << 20;
/// Full-speed bulk packets; high-speed's 512 is a multiple of it.
const PACKET: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Json,
    Data,
}

impl Kind {
    fn byte(self) -> u8 {
        match self {
            Self::Json => b'J',
            Self::Data => b'D',
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub kind: Kind,
    pub payload: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum FrameError {
    UnknownKind(u8),
    TooLong(usize),
}

impl std::fmt::Display for FrameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownKind(kind) => write!(f, "unknown frame kind 0x{kind:02x}"),
            Self::TooLong(len) => {
                write!(f, "a {len}-byte frame is over the {MAX_FRAME}-byte limit")
            }
        }
    }
}

impl std::error::Error for FrameError {}

pub fn header(kind: Kind, len: usize) -> [u8; HEADER_LEN] {
    let mut header = [kind.byte(), 0, 0, 0, 0, 0, 0, 0];
    header[4..].copy_from_slice(&(len as u32).to_le_bytes());
    header
}

/// A data frame (header and bytes). An empty one ends a stream.
pub fn data_frame(bytes: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(HEADER_LEN + bytes.len());
    frame.extend_from_slice(&header(Kind::Data, bytes.len()));
    frame.extend_from_slice(bytes);
    frame
}

/// A JSON frame, padded with a space when it would otherwise end on a
/// packet boundary (see the module docs).
pub fn json_frame<T: Serialize>(message: &T) -> Vec<u8> {
    let mut json = serde_json::to_vec(message).unwrap_or_else(|_| b"{}".to_vec());
    if (HEADER_LEN + json.len()).is_multiple_of(PACKET) {
        json.push(b' ');
    }
    let mut frame = Vec::with_capacity(HEADER_LEN + json.len());
    frame.extend_from_slice(&header(Kind::Json, json.len()));
    frame.extend_from_slice(&json);
    frame
}

/// Splits a byte stream back into frames, however it was chunked.
#[derive(Debug, Default)]
pub struct Decoder {
    buffer: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// The next whole frame, if one has arrived.
    pub fn next_frame(&mut self) -> Option<Result<Frame, FrameError>> {
        if self.buffer.len() < HEADER_LEN {
            return None;
        }
        let kind = match self.buffer[0] {
            b'J' => Kind::Json,
            b'D' => Kind::Data,
            other => return Some(Err(FrameError::UnknownKind(other))),
        };
        let len = u32::from_le_bytes([
            self.buffer[4],
            self.buffer[5],
            self.buffer[6],
            self.buffer[7],
        ]) as usize;
        if len > MAX_FRAME {
            return Some(Err(FrameError::TooLong(len)));
        }
        if self.buffer.len() < HEADER_LEN + len {
            return None;
        }
        let payload = self.buffer[HEADER_LEN..HEADER_LEN + len].to_vec();
        self.buffer.drain(..HEADER_LEN + len);
        Some(Ok(Frame { kind, payload }))
    }

    /// After a [`FrameError`]: drops the byte that broke the frame and every byte up to the next one that could
    /// start a frame (`J` or `D`, three zero bytes, a length in bounds), so the stream after a cut is read again.
    /// Returns how many bytes were dropped.
    pub fn resync(&mut self) -> usize {
        let start = (1..=self.buffer.len())
            .find(|&at| could_start(&self.buffer[at..]))
            .unwrap_or(self.buffer.len());
        self.buffer.drain(..start);
        start
    }

    /// Looks for a JSON frame whose payload starts with `prefix` (a reply's opening, such as
    /// [`HELLO_REPLY_PREFIX`]) and drops every byte before it: what a session before this one left on the link
    /// (the tail of a stream, whose raw bytes can look like a frame header) is never taken for a frame. `true`: the
    /// buffer now starts with that frame. `false`: not yet; the bytes kept are only those that could start it.
    pub fn hunt(&mut self, prefix: &[u8]) -> bool {
        let need = HEADER_LEN + prefix.len();
        let found = (0..self.buffer.len().saturating_sub(need - 1)).find(|&at| {
            let bytes = &self.buffer[at..];
            bytes[0] == b'J' && bytes[1..4] == [0, 0, 0] && bytes[HEADER_LEN..].starts_with(prefix)
        });
        match found {
            Some(at) => {
                self.buffer.drain(..at);
                true
            }
            None => {
                let keep = self.buffer.len().min(need - 1);
                let drop = self.buffer.len() - keep;
                self.buffer.drain(..drop);
                false
            }
        }
    }

    /// Forgets a partial frame, when the link starts over.
    pub fn reset(&mut self) {
        self.buffer.clear();
    }
}

/// Whether `bytes` could be the start of a frame, as far as they go.
fn could_start(bytes: &[u8]) -> bool {
    let kind = matches!(bytes.first(), None | Some(b'J' | b'D'));
    let zeros = bytes.iter().skip(1).take(3).all(|byte| *byte == 0);
    let len = bytes.get(4..HEADER_LEN).is_none_or(|len| {
        u32::from_le_bytes([len[0], len[1], len[2], len[3]]) as usize <= MAX_FRAME
    });
    kind && zeros && len
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RebootInto {
    Emmc,
    UsbBoot,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Request {
    Hello {
        protocol: u32,
        atlas: String,
        /// The most bytes the daemon hands its USB IN endpoint in one write (whole multiples of 512 make no short
        /// packet mid-frame); unset, each frame goes in one write. A knob for a link that wedges on large IN
        /// requests (2026-11-30, a CM5 behind a hub); a daemon that does not know it ignores it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        in_write: Option<u32>,
    },
    Info,
    /// Then data frames, `size` raw image bytes in all, and an empty one.
    Write {
        size: u64,
        /// SHA-256 of the bytes, hex, checked as they arrive.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sha256: Option<String>,
    },
    /// `length` bytes of the disk from `offset`, read only (the disk is opened read-only for it): answered with data
    /// frames, an empty one, then [`Reply::Read`].
    Read {
        offset: u64,
        length: u64,
    },
    /// Reads back what the last write wrote.
    Verify,
    Reboot {
        into: RebootInto,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Writing,
    Verifying,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Emmc {
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manfid: Option<String>,
    /// JEDEC wear estimates (`life_time`: type A and B, `pre_eol_info`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub life_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_eol_info: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Reply {
    Hello {
        protocol: u32,
        daemon: String,
        serial: String,
        model: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revision: Option<String>,
    },
    Info {
        serial: String,
        emmc: Emmc,
    },
    /// The write is accepted: send the data.
    Ready,
    /// `received` of `of` bytes as sent; `written` image bytes on the eMMC
    /// (verifying: read back).
    Progress {
        phase: Phase,
        received: u64,
        of: u64,
        written: u64,
    },
    Written {
        bytes: u64,
        sha256: String,
    },
    Verified {
        ok: bool,
        sha256: String,
    },
    /// After a read's data: the bytes sent and their SHA-256.
    Read {
        bytes: u64,
        sha256: String,
    },
    Ok,
    Error {
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_survive_any_chunking() {
        let mut stream = json_frame(&Request::Info);
        stream.extend(data_frame(b"hello"));
        stream.extend(data_frame(b""));
        for chunk in 1..stream.len() {
            let mut decoder = Decoder::default();
            let mut frames = Vec::new();
            for piece in stream.chunks(chunk) {
                decoder.push(piece);
                while let Some(frame) = decoder.next_frame() {
                    frames.push(frame.unwrap());
                }
            }
            assert_eq!(frames.len(), 3, "chunk {chunk}");
            assert_eq!(frames[1].payload, b"hello");
            assert!(frames[2].payload.is_empty());
            let request: Request = serde_json::from_slice(&frames[0].payload).unwrap();
            assert_eq!(request, Request::Info);
        }
    }

    #[test]
    fn a_stream_cut_mid_frame_is_read_again_from_the_next_frame() {
        // The tail of an abandoned data frame (raw disk bytes, zeros and a stray 'D'), then a whole reply.
        let mut stream = vec![0u8; 700];
        stream.extend(b"D\x01\x02junk");
        stream.extend(vec![0u8; 300]);
        let hello = json_frame(&Reply::Ok);
        stream.extend(&hello);
        let mut decoder = Decoder::default();
        decoder.push(&stream);
        let mut dropped = 0;
        let mut resyncs = 0;
        let frame = loop {
            match decoder.next_frame() {
                Some(Ok(frame)) => break frame,
                Some(Err(_)) => {
                    resyncs += 1;
                    dropped += decoder.resync();
                }
                None => panic!("no frame after {dropped} bytes dropped"),
            }
        };
        assert_eq!(dropped, stream.len() - hello.len());
        assert_eq!(resyncs, 1, "one resync reaches the next frame");
        assert_eq!(
            serde_json::from_slice::<Reply>(&frame.payload).unwrap(),
            Reply::Ok
        );
    }

    #[test]
    fn a_hello_reply_is_found_past_bytes_that_look_like_a_frame() {
        // Leftover stream bytes holding a plausible data header (D, zeros, a length in bounds) right before the reply.
        let mut stream = vec![0u8; 100];
        stream.extend([b'D', 0, 0, 0, 0x00, 0x10, 0, 0]);
        stream.extend(vec![0u8; 50]);
        let reply = json_frame(&Reply::Hello {
            protocol: PROTOCOL,
            daemon: "d".into(),
            serial: "s".into(),
            model: "m".into(),
            revision: None,
        });
        stream.extend(&reply);
        let mut decoder = Decoder::default();
        // Fed in small pieces, as USB hands them over.
        let mut found = false;
        for piece in stream.chunks(7) {
            decoder.push(piece);
            if !found {
                found = decoder.hunt(HELLO_REPLY_PREFIX);
            }
        }
        assert!(found);
        let frame = decoder.next_frame().unwrap().unwrap();
        assert!(matches!(
            serde_json::from_slice::<Reply>(&frame.payload).unwrap(),
            Reply::Hello { .. }
        ));
    }

    #[test]
    fn replies_never_fill_whole_packets() {
        for len in 0..300 {
            let reply = Reply::Error {
                message: "x".repeat(len),
            };
            assert!(!json_frame(&reply).len().is_multiple_of(PACKET), "{len}");
        }
    }

    #[test]
    fn messages_read_as_the_design_writes_them() {
        let write: Request = serde_json::from_str(r#"{"op":"write","size":10}"#).unwrap();
        assert_eq!(
            write,
            Request::Write {
                size: 10,
                sha256: None
            }
        );
        let read: Request =
            serde_json::from_str(r#"{"op":"read","offset":512,"length":4096}"#).unwrap();
        assert_eq!(
            read,
            Request::Read {
                offset: 512,
                length: 4096
            }
        );
        let reboot = serde_json::to_string(&Request::Reboot {
            into: RebootInto::Emmc,
        })
        .unwrap();
        assert_eq!(reboot, r#"{"op":"reboot","into":"emmc"}"#);
    }
}
