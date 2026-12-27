//! Notes and documents: `content:*` and `editor:highlight`.
//!
//! Every `content:*` request names a scope and a path, and one file is read
//! wherever it is ([`ContentService`]); rendering and highlighting read nothing from disk
//! but what the request names. Walking a scope, reading a corpus and
//! highlighting a file are disk and CPU work, so each runs off the
//! connection's task; writes and restores take effect in the order they
//! were asked for.
//!
//! `content:artifact` mints an artifact's address and `content:artifactBytes`
//! answers each load its frame makes, a piece at a time. A refused load is a
//! normal answer carrying its status, as the frame would see it.

#[cfg(test)]
mod tests;

use std::sync::Arc;

use floti_protocol::Bytes;
use floti_protocol::channel::Router;
use floti_protocol::channels::workspace::{
    ArtifactBytes, ArtifactHeader, HighlightSource, ListContentScopes, ListContentSnapshots,
    OpenArtifact, ReadArtifactBytes, ReadContentDocument, RenderContent, ResolveWikilink,
    RestoreContentSnapshot, SearchContent, WikilinkTarget, WriteContent,
};

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext};
use crate::workspace::content::ContentService;
use crate::workspace::render::editor_highlight;

pub(crate) struct Content {
    service: Arc<ContentService>,
    /// Writes and restores, in the order they were asked for.
    changes: Ordered,
}

impl Content {
    pub fn new(context: &FeatureContext) -> crate::Result<Self> {
        Ok(Self {
            service: Arc::new(ContentService::new(
                context.hosted.ledger().shared_store(),
                Arc::clone(&context.workspace.reading),
                Arc::clone(&context.workspace.agent_config),
            )),
            changes: Ordered::default(),
        })
    }
}

impl Feature for Content {
    fn requests<'a>(&'a self, _caller: Caller, router: &mut Router<'a>) {
        let content = &self.service;
        let service = || Arc::clone(content);
        router
            .handle_blocking::<ListContentScopes, _>(move |()| {
                let content = service();
                move || content.scopes()
            })
            .handle_blocking::<ReadContentDocument, _>(move |file| {
                let content = service();
                move || content.document(&file.scope_path, &file.path)
            })
            .handle_blocking::<RenderContent, _>(move |draft| {
                let content = service();
                move || content.render(&draft.scope_path, &draft.path, &draft.source)
            })
            .handle_blocking::<SearchContent, _>(move |search| {
                let content = service();
                move || content.search(&search.scope_path, &search.query)
            })
            .handle_ordered::<WriteContent, _>(&self.changes, move |request| {
                let content = service();
                move || content.write(&request)
            })
            .handle_blocking::<ListContentSnapshots, _>(move |file| {
                let content = service();
                move || content.snapshots(&file.scope_path, &file.path)
            })
            .handle_ordered::<RestoreContentSnapshot, _>(&self.changes, move |request| {
                let content = service();
                move || content.restore(request.id, &request.path)
            })
            .handle_blocking::<OpenArtifact, _>(move |file| {
                let content = service();
                move || content.artifact(&file.scope_path, &file.path)
            })
            .handle_blocking::<ReadArtifactBytes, _>(move |request| {
                let content = service();
                move || {
                    let piece = content.serve_artifact_piece(&request.url, request.offset);
                    Ok(ArtifactBytes {
                        status: piece.response.status,
                        headers: piece
                            .response
                            .headers
                            .into_iter()
                            .map(|(name, value)| ArtifactHeader {
                                name: name.to_owned(),
                                value,
                            })
                            .collect(),
                        total_bytes: piece.total_bytes,
                        body: Bytes(piece.response.body),
                    })
                }
            })
            .handle_blocking::<ResolveWikilink, _>(move |link| {
                let content = service();
                move || {
                    content
                        .wikilink(&link.scope_path, &link.target, &link.from)
                        .map(|path| WikilinkTarget { path })
                }
            })
            .handle_blocking::<HighlightSource, _>(|source| {
                move || Ok(editor_highlight(&source.path, &source.source))
            });
    }
}
