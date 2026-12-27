//! What the host and its keeper say to each other: one frame at a time, each
//! a four-byte little-endian length and then that many bytes of CBOR.
//!
//! The first frame a keeper sends is always [`FromKeeper::Hello`], with the
//! floti version that built it and its link version
//! ([`floti_protocol::KEEPER_LINK_VERSION`]), and a host reads nothing else
//! from a keeper of a link version it does not speak. Serde names each
//! variant, so a later version that adds variants still reads and writes
//! that greeting the same way. A keeper from before the greeting named a
//! link version (2.4.1-preview.7's) leaves it out, and reads as link version
//! 1 ([`UNNAMED_LINK_VERSION`]), which is the link it speaks.
//!
//! Nothing here carries a key, a code or a credential. A program is started
//! with its arguments, its folder and only the variables its backend adds for
//! that launch; the rest of its environment is the keeper's own, which the
//! host gave it when it started the keeper. An agent tool's token is in a
//! file in the launch's own folder, which an argument may name but never
//! holds.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_bytes::ByteBuf;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::session::{ReportedStatus, SessionExit, TermSize};

/// The largest frame either side reads: far more than a screen's redraw or
/// a pty's read, and far less than would hurt to hold.
const MOST_FRAME: usize = 64 << 20;

/// The link version a keeper speaks when its greeting names none: one built
/// before the greeting carried a link version, as 2.4.1-preview.7's was,
/// whose link to its host is link version 1. Apart from the greeting gaining
/// its `link`, that link has not changed since.
pub(crate) const UNNAMED_LINK_VERSION: u32 = 1;

/// Which of the host's two kinds of terminal a program the keeper holds is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeldKind {
    /// A session, with a row in the store.
    Session,
    /// A plain terminal, numbered by the host and recorded nowhere.
    Terminal,
}

/// What the host tells the keeper about a program it started, so that a
/// host starting after a crash knows what each one is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub kind: HeldKind,
    /// The session's row, or the plain terminal's number.
    pub id: i64,
    /// The name it was started with: a plain terminal goes by its shell.
    pub name: String,
    /// The folder it runs in.
    pub cwd: PathBuf,
    /// The launch's own folder, which goes when the program ends.
    pub launch_folder: Option<PathBuf>,
    /// The fingerprint of the device that started it, whose
    /// deliberate quit ends it: a fingerprint names a device and proves
    /// nothing, so no key crosses here.
    #[serde(default)]
    pub opened_by: Option<String>,
    /// How a plain terminal was opened, for its place in the list. None for a
    /// session, and from a keeper or host built before terminals were listed.
    #[serde(default)]
    pub opened_as: Option<OpenedAs>,
}

/// How a plain terminal was opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenedAs {
    /// When, in milliseconds since the epoch.
    pub at_ms: u64,
    /// The fingerprint of the device it was opened from. A phone's is here
    /// alone and not in [`Label::opened_by`], whose quit ends it: a keeper
    /// built before this was kept drops this and keeps that.
    pub fingerprint: String,
    /// The device's name.
    pub device: String,
    /// Whether that device is a phone.
    pub phone: bool,
}

/// How a program the keeper held ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WireExit {
    pub code: u32,
    pub signal: Option<String>,
}

impl From<&SessionExit> for WireExit {
    fn from(exit: &SessionExit) -> Self {
        Self {
            code: exit.code,
            signal: exit.signal.clone(),
        }
    }
}

impl From<WireExit> for SessionExit {
    fn from(exit: WireExit) -> Self {
        Self {
            code: exit.code,
            signal: exit.signal,
        }
    }
}

/// A program the keeper has started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Spawned {
    pub handle: u64,
    pub pid: u32,
}

/// From the host to its keeper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ToKeeper {
    /// Start `program` in a new pty; answered with [`FromKeeper::Started`]
    /// naming `request`.
    Start {
        request: u64,
        program: OsString,
        args: Vec<OsString>,
        cwd: PathBuf,
        /// Only what the launch's backend adds to the keeper's own
        /// environment.
        env: Vec<(OsString, OsString)>,
        cols: u16,
        rows: u16,
    },
    /// What `handle` is, kept for the next host; answered with
    /// [`FromKeeper::Labelled`] naming `request` once it is kept.
    Label {
        request: u64,
        handle: u64,
        label: Label,
    },
    /// Keys typed into `handle`.
    Input { handle: u64, bytes: ByteBuf },
    /// `handle`'s terminal is now this size.
    Resize { handle: u64, cols: u16, rows: u16 },
    /// Ask `handle`'s program to end, as closing the session does, and end its
    /// tree outright once the grace has passed.
    Close { handle: u64 },
    /// End `handle`'s whole tree now.
    EndNow { handle: u64 },
    /// The host has recorded `handle`'s end: the keeper keeps nothing more
    /// of it.
    Forget { handle: u64 },
    /// End every tree, answer [`FromKeeper::Bye`] and exit: a deliberate
    /// stop.
    Shutdown,
}

/// From the keeper to its host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum FromKeeper {
    /// The first frame on every connection: the floti version that built the
    /// keeper, its process and its link version, which a keeper from before
    /// the greeting named one leaves out: that keeper speaks
    /// [`UNNAMED_LINK_VERSION`].
    Hello {
        version: String,
        pid: u32,
        #[serde(default)]
        link: Option<u32>,
    },
    /// One program the keeper holds, sent to a host as it connects: running,
    /// with its screen drawn again and its output from here on, or ended
    /// while no host was there, with how. `status` is what a running one last
    /// reported about itself, which no redraw holds: a keeper from before it
    /// leaves it out, and a host from before it passes it over.
    Held {
        handle: u64,
        label: Option<Box<Label>>,
        pid: u32,
        cols: u16,
        rows: u16,
        redraw: ByteBuf,
        exit: Option<WireExit>,
        #[serde(default)]
        status: Option<Box<ReportedStatus>>,
        /// The title a plain terminal has, which no redraw holds either.
        #[serde(default)]
        title: Option<String>,
    },
    /// Everything it holds has been sent.
    Ready,
    /// The answer to [`ToKeeper::Start`].
    Started {
        request: u64,
        outcome: Result<Spawned, String>,
    },
    /// The answer to [`ToKeeper::Label`]: the label is kept.
    Labelled { request: u64 },
    /// Bytes `handle`'s program wrote, exactly as its pty gave them.
    Data { handle: u64, bytes: ByteBuf },
    /// `handle`'s program has ended. Nothing more comes for it.
    Exited { handle: u64, exit: WireExit },
    /// Every tree has ended and the keeper is exiting.
    Bye,
}

impl FromKeeper {
    /// A running program as a host connecting is told of it.
    pub fn held(
        handle: u64,
        label: Option<Label>,
        pid: u32,
        size: TermSize,
        redraw: Vec<u8>,
        status: Option<ReportedStatus>,
        title: Option<String>,
    ) -> Self {
        Self::Held {
            handle,
            label: label.map(Box::new),
            pid,
            cols: size.cols,
            rows: size.rows,
            redraw: ByteBuf::from(redraw),
            exit: None,
            status: status.map(Box::new),
            title,
        }
    }
}

/// Writes `frame` and flushes it.
pub(crate) async fn write_frame<W, T>(writer: &mut W, frame: &T) -> io::Result<()>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    let mut body = Vec::new();
    ciborium::into_writer(frame, &mut body).map_err(io::Error::other)?;
    let length = u32::try_from(body.len())
        .ok()
        .filter(|length| *length as usize <= MOST_FRAME)
        .ok_or_else(|| io::Error::other("a frame too large to send"))?;
    writer.write_all(&length.to_le_bytes()).await?;
    writer.write_all(&body).await?;
    writer.flush().await
}

/// The next frame, or `None` once the other side has closed the connection
/// between frames.
pub(crate) async fn read_frame<R, T>(reader: &mut R) -> io::Result<Option<T>>
where
    R: AsyncRead + Unpin,
    T: DeserializeOwned,
{
    let mut length = [0u8; 4];
    match reader.read_exact(&mut length).await {
        Ok(_) => {}
        Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(err) => return Err(err),
    }
    let length = u32::from_le_bytes(length) as usize;
    if length > MOST_FRAME {
        return Err(io::Error::other(format!("a frame of {length} bytes")));
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).await?;
    ciborium::from_reader(body.as_slice())
        .map(Some)
        .map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_rest() -> ReportedStatus {
        let mut status = crate::session::ProgramStatus::default();
        status.feed(b"\x1b]7501;state=done\x07", 5);
        status.current().cloned().unwrap()
    }

    /// The frame as builds before the status have it.
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    enum Before {
        Held {
            handle: u64,
            label: Option<Label>,
            pid: u32,
            cols: u16,
            rows: u16,
            redraw: ByteBuf,
            exit: Option<WireExit>,
        },
    }

    #[tokio::test]
    async fn a_held_program_is_read_across_builds_with_and_without_its_status() {
        let before = || Before::Held {
            handle: 7,
            label: None,
            pid: 9,
            cols: 80,
            rows: 24,
            redraw: ByteBuf::from(b"drawn".to_vec()),
            exit: None,
        };
        let held = |status: Option<ReportedStatus>| {
            let title = status.as_ref().map(|_| "a title".to_owned());
            let size = TermSize::new(80, 24);
            FromKeeper::held(7, None, 9, size, b"drawn".to_vec(), status, title)
        };
        let mut old = Vec::new();
        write_frame(&mut old, &before()).await.unwrap();
        let read = read_frame::<_, FromKeeper>(&mut old.as_slice()).await;
        assert_eq!(read.unwrap(), Some(held(None)));
        let mut new = Vec::new();
        write_frame(&mut new, &held(Some(at_rest()))).await.unwrap();
        let read = read_frame::<_, Before>(&mut new.as_slice()).await;
        assert_eq!(read.unwrap(), Some(before()));
    }

    #[test]
    fn a_label_is_read_across_builds_with_and_without_how_it_was_opened() {
        /// The label as builds before the plain terminals' list have it.
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        struct Before {
            kind: HeldKind,
            id: i64,
            name: String,
            cwd: PathBuf,
            launch_folder: Option<PathBuf>,
            opened_by: Option<String>,
        }
        let before = Before {
            kind: HeldKind::Terminal,
            id: 3,
            name: "a shell".to_owned(),
            cwd: PathBuf::from("a folder"),
            launch_folder: None,
            opened_by: None,
        };
        let mut old = Vec::new();
        ciborium::into_writer(&before, &mut old).unwrap();
        let mut label: Label = ciborium::from_reader(old.as_slice()).unwrap();
        assert_eq!(label.opened_as, None);
        label.opened_as = Some(OpenedAs {
            at_ms: 5,
            fingerprint: "SHA256:a phone".to_owned(),
            device: "a phone".to_owned(),
            phone: true,
        });
        let mut new = Vec::new();
        ciborium::into_writer(&label, &mut new).unwrap();
        let read: Before = ciborium::from_reader(new.as_slice()).unwrap();
        assert_eq!(read, before);
    }

    #[tokio::test]
    async fn every_frame_reads_back_as_it_was_written_and_a_close_between_frames_is_the_end() {
        let frames = vec![
            FromKeeper::Hello {
                version: "1.2.3".to_owned(),
                pid: 42,
                link: Some(1),
            },
            FromKeeper::held(
                7,
                Some(Label {
                    kind: HeldKind::Terminal,
                    id: 3,
                    name: "a shell".to_owned(),
                    cwd: PathBuf::from("a folder with spaces"),
                    launch_folder: None,
                    opened_by: Some("SHA256:a device".to_owned()),
                    opened_as: Some(OpenedAs {
                        at_ms: 5,
                        fingerprint: "SHA256:a phone".to_owned(),
                        device: "a phone".to_owned(),
                        phone: true,
                    }),
                }),
                9,
                TermSize::new(80, 24),
                b"\x1b[2Jdrawn".to_vec(),
                Some(at_rest()),
                Some("a title".to_owned()),
            ),
            FromKeeper::Data {
                handle: 7,
                bytes: ByteBuf::from(vec![0, 255, 27]),
            },
            FromKeeper::Started {
                request: 1,
                outcome: Err("no such program".to_owned()),
            },
        ];
        let mut bytes = Vec::new();
        for frame in &frames {
            write_frame(&mut bytes, frame).await.unwrap();
        }
        let mut reader = bytes.as_slice();
        let mut read = Vec::new();
        while let Some(frame) = read_frame::<_, FromKeeper>(&mut reader).await.unwrap() {
            read.push(frame);
        }
        assert_eq!(read, frames);
    }

    #[tokio::test]
    async fn a_frame_longer_than_the_limit_is_refused_before_it_is_read() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&u32::MAX.to_le_bytes());
        let mut reader = bytes.as_slice();
        assert!(read_frame::<_, ToKeeper>(&mut reader).await.is_err());
    }
}
