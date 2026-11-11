//! Reassembly of the server message from s2c 0x04D fragments
//! (vendor/server/src/map/packets/s2c/0x04d_fragments_servmes.h).
//!
//! The server sends at most 236 bytes for each request. The client asks for
//! the next offset until it holds `size_total` bytes.

/// Largest message this client accepts. The limit of the original is not observed.
const MAX_TOTAL: usize = 16 * 1024;

const HEADER_LEN: usize = 20;
const SERVER_MESSAGE: u8 = 1;

/// What one fragment asks of the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FragmentOutcome {
    /// Not a server message fragment, or not the one this fetch awaits.
    Ignored,
    /// Request the message again from `offset`, echoing `timestamp`.
    Request { timestamp: i32, offset: i32 },
    /// The whole message, without its terminator.
    Complete(Vec<u8>),
}

/// One server message fetch. It holds the bytes received so far.
#[derive(Debug, Default)]
pub struct ServerMessageFetch {
    buf: Vec<u8>,
}

impl ServerMessageFetch {
    /// Applies the body of one s2c 0x04D packet.
    pub fn on_fragment(&mut self, data: &[u8]) -> FragmentOutcome {
        let Some(header) = data.get(..HEADER_LEN) else {
            return FragmentOutcome::Ignored;
        };
        let word = |at: usize| i32::from_le_bytes(header[at..at + 4].try_into().unwrap());
        let (command, result, kind) = (header[0], header[1] as i8, header[2]);
        let (timestamp, total, offset, size) = (word(4), word(8), word(12), word(16));
        if !matches!(command, 1 | 2) || result != 1 || kind != SERVER_MESSAGE {
            return FragmentOutcome::Ignored;
        }
        let (Ok(total), Ok(offset), Ok(size)) = (
            usize::try_from(total),
            usize::try_from(offset),
            usize::try_from(size),
        ) else {
            return FragmentOutcome::Ignored;
        };
        let Some(bytes) = data.get(HEADER_LEN..HEADER_LEN + size) else {
            return FragmentOutcome::Ignored;
        };
        // A repeated or out-of-order fragment does not match the bytes held.
        if size == 0 || total > MAX_TOTAL || offset != self.buf.len() || offset + size > total {
            return FragmentOutcome::Ignored;
        }
        self.buf.extend_from_slice(bytes);
        if self.buf.len() < total {
            return FragmentOutcome::Request {
                timestamp,
                offset: self.buf.len() as i32,
            };
        }
        let mut message = std::mem::take(&mut self.buf);
        if let Some(end) = message.iter().position(|&b| b == 0) {
            message.truncate(end);
        }
        FragmentOutcome::Complete(message)
    }
}

/// The welcome the reference prints at login between the area line and the
/// server message (kuluu-next-hf9f,
/// artifacts/nameplate-size-20261110/reference-v33-chatlife). The world name
/// is the lobby's; without one there is no line.
pub(crate) fn welcome_line(world_name: &str) -> Option<crate::state::ChatLine> {
    (!world_name.is_empty()).then(|| {
        crate::state::ChatLine::plain(
            crate::state::ChatChannel::ServerMessage,
            "",
            format!("<<< Welcome to {world_name}! >>>"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fragment(command: u8, total: i32, offset: i32, bytes: &[u8]) -> Vec<u8> {
        let mut data = vec![command, 1, SERVER_MESSAGE, 2];
        data.extend_from_slice(&77i32.to_le_bytes());
        data.extend_from_slice(&total.to_le_bytes());
        data.extend_from_slice(&offset.to_le_bytes());
        data.extend_from_slice(&(bytes.len() as i32).to_le_bytes());
        data.extend_from_slice(bytes);
        data
    }

    #[test]
    fn a_single_fragment_completes_without_its_terminator() {
        let mut fetch = ServerMessageFetch::default();
        assert_eq!(
            fetch.on_fragment(&fragment(1, 6, 0, b"hello\0")),
            FragmentOutcome::Complete(b"hello".to_vec())
        );
    }

    #[test]
    fn a_long_message_requests_the_next_offset_and_joins_the_parts() {
        let mut fetch = ServerMessageFetch::default();
        assert_eq!(
            fetch.on_fragment(&fragment(1, 8, 0, b"abcd")),
            FragmentOutcome::Request {
                timestamp: 77,
                offset: 4
            }
        );
        // A retried first fragment does not repeat its bytes.
        assert_eq!(
            fetch.on_fragment(&fragment(1, 8, 0, b"abcd")),
            FragmentOutcome::Ignored
        );
        assert_eq!(
            fetch.on_fragment(&fragment(2, 8, 4, b"efg\0")),
            FragmentOutcome::Complete(b"abcdefg".to_vec())
        );
    }

    #[test]
    fn other_fragment_kinds_and_short_bodies_are_ignored() {
        let mut fetch = ServerMessageFetch::default();
        let mut ranking = fragment(1, 6, 0, b"hello\0");
        ranking[2] = 2;
        assert_eq!(fetch.on_fragment(&ranking), FragmentOutcome::Ignored);
        assert_eq!(fetch.on_fragment(&[1, 1, 1]), FragmentOutcome::Ignored);
        let mut truncated = fragment(1, 6, 0, b"hello\0");
        truncated.truncate(22);
        assert_eq!(fetch.on_fragment(&truncated), FragmentOutcome::Ignored);
    }

    #[test]
    fn the_welcome_names_the_world_and_needs_a_name() {
        let line = welcome_line("Nameless").expect("named world");
        assert_eq!(line.text, "<<< Welcome to Nameless! >>>");
        assert_eq!(line.channel, crate::state::ChatChannel::ServerMessage);
        assert!(welcome_line("").is_none());
    }
}
