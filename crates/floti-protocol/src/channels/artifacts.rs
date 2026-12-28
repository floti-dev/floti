//! The pages agents made that the host keeps: `artifacts:*`.
//!
//! An artifact is a page with its files and its versions, kept by the host
//! that made it whatever becomes of the session, the project or the agent. A
//! version never changes, so a client may keep its files by their hash. Every
//! version is shown as HTML: one written in Markdown was made into a page
//! when it was published, with its source beside it.
//!
//! A client frames a version's `entry` from the files `artifacts:file`
//! serves, with the `headers` that come with their list and no other, on an
//! origin that holds nothing else.
//!
//! Neither these names nor these types are the older `content:artifact*`,
//! which are HTML files opened from the Files view.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::backend::BackendId;
use crate::bytes::Bytes;
use crate::channel::Catalogue;

pub fn declare(catalogue: &mut Catalogue) {
    catalogue
        .event::<ArtifactsList>()
        .request::<ArtifactsVersions>()
        .request::<ArtifactsFiles>()
        .request::<ArtifactsFile>()
        .request::<ArtifactsPicture>()
        .request::<ArtifactsDelete>()
        .request::<ArtifactsRestore>()
        .request::<ArtifactsShare>();
}

event_channel! {
    /// Every artifact the host keeps, whole on every change: a version made,
    /// a picture drawn, one deleted.
    ArtifactsList = "artifacts:list", state KeptArtifacts
}

request_channel! {
    /// The versions of one artifact, the newest first. Fails with a sentence
    /// when there is no such artifact.
    ArtifactsVersions = "artifacts:versions", ArtifactVersionsRequest => ArtifactVersions
}

request_channel! {
    /// What one version is made of. Fails with a sentence when there is no
    /// such version.
    ArtifactsFiles = "artifacts:files", ArtifactVersionRequest => ArtifactFiles
}

request_channel! {
    /// One file of a version, from an offset.
    ArtifactsFile = "artifacts:file", ArtifactFileRequest => ArtifactFile
}

request_channel! {
    /// The picture of a version, or gives it one: the first a client that has
    /// drawn it sends is kept, and a later one changes nothing. Fails with a
    /// sentence for a version that is not there and for a picture that is not
    /// one.
    ArtifactsPicture = "artifacts:picture", ArtifactPictureRequest => ArtifactPictureAnswer
}

request_channel! {
    /// Deletes an artifact with every version. Fails with a sentence when
    /// there is no such artifact.
    ArtifactsDelete = "artifacts:delete", ArtifactDeleteRequest => ()
}

request_channel! {
    /// Brings back an artifact an agent deleted, with its versions and its
    /// links (protocol 4.35). The host holds the last ten until it stops.
    /// Fails with a sentence for one it does not hold, as every one the user
    /// deleted.
    ArtifactsRestore = "artifacts:restore", ArtifactRestoreRequest => ()
}

request_channel! {
    /// Shares an artifact by a link, or stops. What is shared is told on
    /// `shares:state`. A link opens the newest version and stays, through a
    /// restart of the host too, until it is stopped or the artifact is
    /// deleted; an artifact shared again gets another. A share is refused
    /// while `sharePages` is off, a stop never is.
    ArtifactsShare = "artifacts:share", ArtifactShareRequest => ()
}

/// The most body bytes one `artifacts:file` answer carries: 4 MiB, as a
/// `plugins:file` answer does.
pub const ARTIFACT_FILE_PIECE_LEN: u64 = crate::channels::plugins::PLUGIN_FILE_PIECE_LEN;

/// The most files one version has.
pub const ARTIFACT_FILES_MAX: usize = 2000;

/// The most bytes a version's picture has.
pub const ARTIFACT_PICTURE_MAX: usize = 2 * 1024 * 1024;

/// What an artifact's version was written as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub enum KeptArtifactKind {
    Html,
    Markdown,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct KeptArtifacts {
    /// The one changed last first.
    pub artifacts: Vec<KeptArtifact>,
}

/// One artifact, by its newest version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct KeptArtifact {
    /// The same for every version.
    pub id: String,
    pub title: String,
    /// One line saying what it is, or empty.
    pub summary: String,
    pub kind: KeptArtifactKind,
    /// The newest version's number. The first is 1.
    pub version: u32,
    /// The row id of the session that made the newest version, whose record
    /// may be gone. Null when no session did.
    #[ts(type = "number | null")]
    pub session: Option<u64>,
    /// The lasting id of that session (`SessionRecord.thread`), so the one that
    /// goes on with its work has the artifact too. Absent when no session made
    /// it, when its record is gone, and from a host before protocol 4.31.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub thread: Option<String>,
    /// What that session was called when it did, or null.
    pub session_title: Option<String>,
    /// The backend that session runs on.
    pub backend: BackendId,
    /// When the first version was made, in ISO 8601.
    pub created_at: String,
    /// When the newest version was made, in ISO 8601.
    pub updated_at: String,
    /// Whether the newest version has a picture (`artifacts:picture`).
    pub picture: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactVersionsRequest {
    pub artifact: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactVersions {
    /// The newest first.
    pub versions: Vec<ArtifactVersion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactVersion {
    pub number: u32,
    pub kind: KeptArtifactKind,
    /// The session that goes on with the conversation of the one that made
    /// this version: that one itself, or a later one that resumed it. Null
    /// when no session made it.
    #[ts(type = "number | null")]
    pub session: Option<u64>,
    pub session_title: Option<String>,
    pub backend: BackendId,
    /// In ISO 8601.
    pub made_at: String,
    pub picture: bool,
}

/// One version of one artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactVersionRequest {
    pub artifact: String,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactFiles {
    /// The path of the file to open, at the top of the version: always HTML.
    pub entry: String,
    /// The headers every file is served with, wherever the version is shown:
    /// its `Content-Security-Policy`, and what lets the page's own files load
    /// in the origin the policy gives it.
    pub headers: BTreeMap<String, String>,
    /// At most 2,000, in the order of their paths.
    pub files: Vec<ArtifactFileEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactFileEntry {
    /// The path `artifacts:file` takes: `/` between its parts, not
    /// percent-encoded.
    pub path: String,
    #[ts(type = "number")]
    pub bytes: u64,
    /// The SHA-256 of its content, as lowercase hex.
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactFileRequest {
    pub artifact: String,
    pub version: u32,
    /// The path on the version's origin, percent-decoded, without its leading
    /// `/`.
    pub path: String,
    /// Where in the file to start. Left out, it starts at the first byte.
    #[serde(default)]
    #[ts(type = "number")]
    pub offset: u64,
}

/// One file of a version, or the part of it from an offset.
///
/// A client reads from `offset + body.length` until it holds `totalBytes`.
/// An offset at or past the end answers 200 with an empty body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactFile {
    /// 200, or 404 for a version or a file that is not there.
    pub status: u16,
    /// What the file is served as, or `text/plain` for a refusal's text.
    pub content_type: String,
    /// The length of the whole file, or of the refusal.
    #[ts(type = "number")]
    pub total_bytes: u64,
    pub body: Bytes,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactPictureRequest {
    pub artifact: String,
    pub version: u32,
    /// The picture to give it: a PNG, JPEG or WebP of at most 2 MiB. Absent,
    /// this asks for the one it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub draw: Option<Bytes>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactPictureAnswer {
    /// Null when it has none, and to a request that gave one.
    pub picture: Option<ArtifactPicture>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactPicture {
    pub content_type: String,
    pub body: Bytes,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactDeleteRequest {
    pub artifact: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactRestoreRequest {
    pub artifact: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactShareRequest {
    pub artifact: String,
    /// Whether to share it, or to stop.
    pub share: bool,
    /// Whether the link for anybody on the internet is meant, or the one on
    /// the tailnet. Absent, a share is on the tailnet and a stop ends both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub public: Option<bool>,
}
