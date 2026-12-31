//! The events of a server-sent stream, taken whole out of the pieces they come
//! in, so that nothing is ever put into the middle of one.

use bytes::Bytes;

/// The most one event may hold. A model's answer comes in small ones; the last
/// of the Responses kind holds the whole answer.
const EVENT_MAX: usize = 64 * 1024 * 1024;

#[derive(Debug, Default)]
pub struct Events {
    rest: Vec<u8>,
    /// How much of `rest` was looked through for an end.
    looked: usize,
}

impl Events {
    /// The events that are whole with `piece`, each as it came, its empty line
    /// included.
    pub fn take(&mut self, piece: &[u8]) -> Vec<Bytes> {
        self.rest.extend_from_slice(piece);
        let mut events = Vec::new();
        let mut from = 0;
        while let Some(end) = end_of_event(&self.rest, from.max(self.looked)) {
            events.push(Bytes::copy_from_slice(&self.rest[from..end]));
            from = end;
        }
        self.rest.drain(..from);
        // The last bytes can be the beginning of an end.
        self.looked = self.rest.len().saturating_sub(3);
        if self.rest.len() > EVENT_MAX {
            self.rest = Vec::new();
            self.looked = 0;
        }
        events
    }
}

/// Where the event that is not over at `from` ends: past its empty line.
fn end_of_event(bytes: &[u8], from: usize) -> Option<usize> {
    let ends = (from..bytes.len()).filter(|&at| bytes[at] == b'\n');
    ends.into_iter().find_map(|at| {
        let rest = &bytes[at + 1..];
        if rest.starts_with(b"\n") {
            Some(at + 2)
        } else if rest.starts_with(b"\r\n") {
            Some(at + 3)
        } else {
            None
        }
    })
}

/// The first line of data of `event`, or `None` for a comment.
pub fn data(event: &[u8]) -> Option<&[u8]> {
    event
        .split(|byte| *byte == b'\n')
        .find_map(|line| line.strip_prefix(b"data:"))
        .map(<[u8]>::trim_ascii)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_whole_wherever_the_pieces_are_cut() {
        let stream = b"event: a\ndata: {\"n\":1}\n\n: life\n\ndata: 2\r\n\r\ndata: rest";
        for cut in 0..stream.len() {
            let mut events = Events::default();
            let mut came = events.take(&stream[..cut]);
            came.extend(events.take(&stream[cut..]));
            assert_eq!(
                came,
                [
                    &b"event: a\ndata: {\"n\":1}\n\n"[..],
                    b": life\n\n",
                    b"data: 2\r\n\r\n"
                ],
                "cut at {cut}"
            );
        }
    }

    #[test]
    fn the_data_of_an_event_is_told_from_a_comment() {
        assert_eq!(data(b"event: a\ndata: {}\n\n"), Some(&b"{}"[..]));
        assert_eq!(data(b": life\n\n"), None);
    }
}
