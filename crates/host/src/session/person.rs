//! Whether the bytes a client sent into a session are a person typing.
//!
//! A terminal answers its program's queries on the same stream a person's keys
//! come on: a cursor position, the device attributes, a colour, a focus change
//! or a mouse report. None of those leaves anything in the program's prompt
//! box, so none of them is a person having typed there. Nothing else is
//! looked at: any other byte counts, whatever it means to the program.

/// Whether `bytes` hold anything but a terminal's own replies.
pub(super) fn is_a_person_typing(bytes: &[u8]) -> bool {
    let mut rest = bytes;
    if rest.is_empty() {
        return false;
    }
    while !rest.is_empty() {
        match reply_len(rest) {
            Some(len) => rest = &rest[len..],
            None => return true,
        }
    }
    false
}

/// Whether `bytes` are nothing but answers to a program's queries: a
/// terminal's own replies with no focus change or mouse report among them,
/// which come of what its user does.
pub(super) fn only_answers(bytes: &[u8]) -> bool {
    !bytes.is_empty()
        && !is_a_person_typing(bytes)
        && !holds_the_mouse(bytes)
        && !bytes
            .windows(3)
            .any(|begins| begins == b"\x1b[I" || begins == b"\x1b[O")
}

/// Whether `bytes` hold a mouse report. It leaves nothing in a prompt box, so
/// it is no typing, but it may choose in a dialog. Only the form
/// [`is_a_person_typing`] passes over is looked for: it takes any other for
/// typing.
pub(super) fn holds_the_mouse(bytes: &[u8]) -> bool {
    bytes.windows(3).any(|begins| begins == b"\x1b[<")
}

/// What one message of a client's input is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Sent {
    /// A person typed.
    pub person: bool,
    /// It ends as a key and as the first bytes of a reply both do (`ESC`,
    /// `ESC [`): it counts as a person's until more comes.
    pub unsure: bool,
    /// It holds a mouse report ([`holds_the_mouse`]).
    pub mouse: bool,
}

/// The most of a reply kept to be judged with the rest of it. A longer one is
/// taken for typing.
const REPLY_MOST: usize = 256 * 1024;

/// What a client sends, judged message by message. A client out of credit
/// sends what it can of a reply and the rest once it is granted more, and
/// neither piece is a person typing.
#[derive(Debug, Default)]
pub(super) struct Input {
    /// The beginning of a reply that the last message ended in.
    begun: Vec<u8>,
}

impl Input {
    pub fn judge(&mut self, bytes: &[u8]) -> Sent {
        let mut whole = std::mem::take(&mut self.begun);
        if !is_a_person_typing(bytes) {
            return Sent {
                person: false,
                unsure: false,
                mouse: holds_the_mouse(bytes),
            };
        }
        whole.extend_from_slice(bytes);
        let mut rest = &whole[..];
        while let Some(len) = reply_len(rest) {
            rest = &rest[len..];
        }
        let begun = begins_a_reply(rest) && rest.len() <= REPLY_MOST;
        let unsure = begun && rest.len() < 3;
        if begun {
            self.begun = rest.to_vec();
        }
        Sent {
            person: !rest.is_empty() && (!begun || unsure),
            unsure,
            mouse: holds_the_mouse(&whole),
        }
    }
}

/// Whether `bytes` are the beginning of a terminal reply and more is to come.
fn begins_a_reply(bytes: &[u8]) -> bool {
    let parameter = |byte: &u8| (0x20..=0x3f).contains(byte);
    match bytes {
        [0x1b] => true,
        [0x1b, b'[', body @ ..] => body.iter().all(parameter),
        [0x1b, b']', body @ ..] => {
            let number = body.iter().take_while(|byte| byte.is_ascii_digit()).count();
            string_len(body).is_none()
                && (number == body.len() || (number > 0 && body[number] == b';'))
        }
        [0x1b, b'P', body @ ..] => {
            string_len(body).is_none()
                && (body.iter().all(parameter)
                    || body
                        .iter()
                        .find(|byte| !parameter(byte))
                        .is_some_and(|byte| matches!(byte, b'|' | b'r')))
        }
        _ => false,
    }
}

/// The length of the terminal reply `bytes` begin with, if they begin with one.
fn reply_len(bytes: &[u8]) -> Option<usize> {
    match bytes {
        [0x1b, b'[', body @ ..] => control_sequence_len(body).map(|len| len + 2),
        [0x1b, b']' | b'P', body @ ..] => string_len(body).map(|len| len + 2),
        _ => None,
    }
}

/// A control sequence's length after `ESC [`, when it is one a terminal
/// answers with: focus in and out, a report (cursor position, device
/// attributes, status, mode, window) or a mouse report.
fn control_sequence_len(body: &[u8]) -> Option<usize> {
    let end = body.iter().position(|byte| (0x40..=0x7e).contains(byte))?;
    let (parameters, last) = (&body[..end], body[end]);
    let plain = parameters
        .iter()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b';' | b'?' | b'>' | b'<' | b'$'));
    let reply = match last {
        b'I' | b'O' => parameters.is_empty(),
        b'c' | b'R' | b'n' | b't' | b'y' => plain,
        b'M' | b'm' => plain && parameters.first() == Some(&b'<'),
        _ => false,
    };
    reply.then_some(end + 1)
}

/// The length of an OSC or DCS string after `ESC ]` or `ESC P`, up to and
/// including its terminator (BEL or `ESC \`).
fn string_len(body: &[u8]) -> Option<usize> {
    body.iter().enumerate().find_map(|(at, byte)| match byte {
        0x07 => Some(at + 1),
        0x1b if body.get(at + 1) == Some(&b'\\') => Some(at + 2),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::{Input, REPLY_MOST, holds_the_mouse, is_a_person_typing, only_answers};

    #[test]
    fn a_mouse_report_is_found_wherever_it_stands_and_no_other_reply_is_one() {
        for mouse in [
            &b"\x1b[<0;10;5M"[..],
            b"\x1b[<0;10;5m",
            b"\x1b[I\x1b[<35;1;1M",
        ] {
            assert!(holds_the_mouse(mouse), "{mouse:?}");
            assert!(!is_a_person_typing(mouse), "{mouse:?}");
        }
        // Its older forms are typing already.
        for older in [&b"\x1b[M !!"[..], b"\x1b[32;10;5M"] {
            assert!(holds_the_mouse(older) || is_a_person_typing(older));
        }
        for other in [&b"\x1b[12;40R"[..], b"\x1b[?62;4c", b"\x1b[I", b"x", b""] {
            assert!(!holds_the_mouse(other), "{other:?}");
        }
    }

    #[test]
    fn keys_are_a_person_typing() {
        for keys in [
            &b"a"[..],
            b"hello\r",
            b"\x1b",
            b"\x1b[A",
            b"\x1b[200~pasted\x1b[201~",
            b"\r",
            b"\x7f",
            "é".as_bytes(),
        ] {
            assert!(is_a_person_typing(keys), "{keys:?}");
        }
    }

    #[test]
    fn a_terminals_own_replies_are_not() {
        for reply in [
            &b""[..],
            b"\x1b[I",
            b"\x1b[O",
            b"\x1b[12;40R",
            b"\x1b[?62;4c",
            b"\x1b[>0;276;0c",
            b"\x1b[0n",
            b"\x1b[?2004;2$y",
            b"\x1b[8;40;120t",
            b"\x1b[<0;12;3M",
            b"\x1b[<0;12;3m",
            b"\x1b]11;rgb:0000/0000/0000\x07",
            b"\x1b]10;rgb:ffff/ffff/ffff\x1b\\",
            b"\x1bP>|xterm.js(5)\x1b\\",
            b"\x1b[I\x1b[12;40R\x1b[?62;4c",
        ] {
            assert!(!is_a_person_typing(reply), "{reply:?}");
        }
    }

    /// Whether each of `messages`, sent one after another, is a person typing.
    fn persons(messages: &[&[u8]]) -> Vec<bool> {
        let mut input = Input::default();
        messages
            .iter()
            .map(|bytes| input.judge(bytes).person)
            .collect()
    }

    #[test]
    fn a_reply_that_comes_in_pieces_is_no_person_typing() {
        for reply in [
            &b"\x1b[12;40R"[..],
            b"\x1b[?62;4c",
            b"\x1b]11;rgb:0000/0000/0000\x07",
            b"\x1b]10;rgb:ffff/ffff/ffff\x1b\\",
            b"\x1bP>|xterm.js(5)\x1b\\",
        ] {
            for at in 1..reply.len() {
                let mut input = Input::default();
                let first = input.judge(&reply[..at]);
                // Up to two bytes of it are a key as well.
                assert_eq!((first.person, first.unsure), (at < 3, at < 3), "{at}");
                let rest = input.judge(&reply[at..]);
                assert!(!rest.person && !rest.unsure, "{reply:?} at {at}");
            }
        }
        assert_eq!(
            persons(&[b"\x1b[1", b"2;4", b"0R", b"x"]),
            [false, false, false, true]
        );
        let mouse = Input::default().judge(b"\x1b[<0;10");
        assert!(mouse.mouse && !mouse.person);
    }

    #[test]
    fn a_key_that_looks_like_the_beginning_of_a_reply_is_a_person_typing() {
        // Escape, and then what is typed or answered after it.
        assert_eq!(persons(&[b"\x1b", b"x"]), [true, true]);
        assert_eq!(persons(&[b"\x1b", b"\x1b[12;40R"]), [true, false]);
        // Alt and a bracket, then words.
        assert_eq!(persons(&[b"\x1b]", b"h", b"i"]), [true, true, true]);
        // An arrow in two pieces, and a key after a piece of a reply.
        assert_eq!(persons(&[b"\x1b[1;5", b"A"]), [false, true]);
        assert_eq!(persons(&[b"typed\x1b[12;4"]), [true]);
        // Nothing is waited on without an end.
        let mut input = Input::default();
        assert!(!input.judge(b"\x1b]52;").person);
        assert!(input.judge(&vec![b'a'; REPLY_MOST]).person);
        assert!(input.begun.is_empty());
    }

    #[test]
    fn only_what_a_program_asked_for_is_an_answer() {
        for answer in [
            &b"\x1b[12;40R"[..],
            b"\x1b]11;rgb:0000/0000/0000\x07",
            b"\x1b[12;40R\x1b[?62;4c",
        ] {
            assert!(only_answers(answer), "{answer:?}");
        }
        for other in [
            &b""[..],
            b"x",
            b"\x1b[I",
            b"\x1b[O\x1b[12;40R",
            b"\x1b[<0;12;3M",
            b"\x1b[12;40Rx",
        ] {
            assert!(!only_answers(other), "{other:?}");
        }
    }

    #[test]
    fn a_reply_with_a_key_after_it_is_a_person_typing() {
        assert!(is_a_person_typing(b"\x1b[12;40Rx"));
        assert!(is_a_person_typing(b"x\x1b[I"));
        // An unfinished sequence is not a reply.
        assert!(is_a_person_typing(b"\x1b[12;4"));
    }
}
