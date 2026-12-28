//! Workspace templates: every `template:*` channel, and `workspace:create`.
//!
//! The templates folder is `templates` in the host's config folder. The
//! shipped README and example are written there when the feature starts and
//! only when the folder is absent; after that it is the user's, and the host
//! writes there only when a client asks it to create, rename, describe,
//! fill, import into or delete a template, each confined to one template's
//! folder.
//!
//! Reading a template walks its folder off the connection's task, and every
//! change (and `workspace:create`) takes effect in the order it was asked
//! for.
//!
//! `workspace:create` makes the workspace, then adds it to the scan roots unless
//! a root already covers it, so the launcher sees what the user made without
//! listing it twice. The outcome carries the roots after.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use floti_protocol::channel::Router;
use floti_protocol::channels::workspace::{
    CreateTemplate, CreateWorkspace, CreateWorkspaceOutcome, CreateWorkspaceRequest,
    DeleteTemplate, ImportIntoTemplate, ListTemplates, PreviewFolderTemplate, PreviewTemplate,
    ReadTemplateDetail, RenameTemplate, SaveFolderAsTemplate, SubstituteTemplateFile,
    TemplateImportResult, WorkspaceMode, WriteTemplateMetadata,
};

use super::blocking::{BlockingRoutes, Ordered};
use super::{Caller, Feature, FeatureContext};
use crate::agent_config::{ConfigAgents, normalize};
use crate::server::hosted::Hosted;
use crate::workspace::discovery::add_roots;
use crate::workspace::settings::SettingsService;
use crate::workspace::templates::authoring::{
    create_template, delete_template, import_into_template, make_substitutable,
    preview_folder_as_template, read_template_detail, rename_template, save_folder_as_template,
    write_template_metadata,
};
use crate::workspace::templates::import::resolve_import;
use crate::workspace::templates::reader::{list_templates, preview_template};
use crate::workspace::templates::seed::seed_templates;
use crate::workspace::templates::workspace::create_workspace;
use crate::workspace::templates::{below, templates_folder};

pub(crate) struct Templates {
    shared: Arc<Shared>,
    /// Every change to the templates folder and every workspace made from
    /// it, in the order they were asked for.
    changes: Ordered,
}

/// What every template request reads.
struct Shared {
    hosted: Arc<Hosted>,
    settings: Arc<SettingsService>,
    dir: PathBuf,
}

impl Templates {
    pub fn new(context: &FeatureContext) -> crate::Result<Self> {
        let dir = templates_folder(&context.workspace.folders);
        // A folder that could not be seeded is not a host that cannot start:
        // the picker still has the built-in scaffold, and the listing names
        // the folder it could not read. A host whose config folder is another
        // host's to write seeds nothing there.
        if !context.workspace.run.config_read_only
            && let Some(problem) = seed_templates(&dir).problem
        {
            log_line!("floti host: {problem}");
        }
        Ok(Self {
            shared: Arc::new(Shared {
                hosted: Arc::clone(&context.hosted),
                settings: Arc::clone(&context.workspace.settings),
                dir,
            }),
            changes: Ordered::default(),
        })
    }

    /// Making a workspace, for what inside the host does.
    pub fn handle(&self) -> WorkspacesHandle {
        WorkspacesHandle(Arc::downgrade(&self.shared))
    }
}

/// Making a workspace, for the tool that does. Holds the feature weakly.
#[derive(Clone)]
pub(crate) struct WorkspacesHandle(Weak<Shared>);

impl WorkspacesHandle {
    /// Makes the workspace `folder`, which is not there yet, from `template`
    /// or Starter, as the user's own New workspace does. Blocking.
    ///
    /// # Errors
    ///
    /// It is outside every folder Floti scans, or `may_write` lets the caller
    /// write nothing there, or it could not be made.
    pub fn make(
        &self,
        folder: &Path,
        template: Option<String>,
        may_write: impl FnOnce(&Path) -> bool,
    ) -> Result<CreateWorkspaceOutcome, String> {
        let shared = self
            .0
            .upgrade()
            .ok_or_else(|| "The host is stopping.".to_owned())?;
        let (Some(dir), Some(name)) = (folder.parent(), folder.file_name()) else {
            return Err(format!("{} is not a new folder.", folder.display()));
        };
        let roots = shared
            .settings
            .read()
            .map_err(|err| err.to_string())?
            .scan_roots;
        if !roots.iter().any(|root| covers(Path::new(root), dir)) {
            return Err(format!(
                "{} is in none of the folders Floti scans ({}), and only the user adds one.",
                folder.display(),
                roots.join(", ")
            ));
        }
        if !may_write(&folder.join("AGENTS.md")) {
            return Err(
                "This session's mode or rules do not let it write files there, so nothing was made."
                    .to_owned(),
            );
        }
        shared.workspace(&CreateWorkspaceRequest {
            mode: WorkspaceMode::New,
            dir: dir.display().to_string(),
            name: Some(name.to_string_lossy().into_owned()),
            template,
        })
    }
}

impl Shared {
    fn workspace(
        &self,
        request: &CreateWorkspaceRequest,
    ) -> Result<CreateWorkspaceOutcome, String> {
        let made = create_workspace(request, Some(&self.dir))?;
        let current = self
            .settings
            .read()
            .map_err(|err| err.to_string())?
            .scan_roots;
        let roots = match &made.path {
            Some(path) if !current.iter().any(|root| covers(Path::new(root), path)) => {
                add_roots(&self.settings, &[path.display().to_string()])?
            }
            _ => current,
        };
        Ok(CreateWorkspaceOutcome {
            path: made.path.map(|path| path.display().to_string()),
            created: made.created,
            problems: made.problems,
            roots,
        })
    }

    fn import(
        &self,
        request: &floti_protocol::channels::workspace::ImportIntoTemplateRequest,
    ) -> TemplateImportResult {
        let refused = |problems: Vec<String>| TemplateImportResult {
            ok: false,
            created: Vec::new(),
            replaced: Vec::new(),
            problems,
        };
        let agents = ConfigAgents::of(self.hosted.backends());
        let (files, skipped) = match resolve_import(&agents, request) {
            Ok(resolved) => resolved,
            Err(problem) => return refused(vec![problem]),
        };
        if files.is_empty() {
            return refused(if skipped.is_empty() {
                vec!["Nothing was selected.".to_owned()]
            } else {
                skipped
            });
        }
        let mut result = import_into_template(&self.dir, &request.template, &files);
        result.problems.splice(0..0, skipped);
        result
    }
}

/// Whether the scan root `root` already lists `path`: it is the root or
/// somewhere under it.
fn covers(root: &Path, path: &Path) -> bool {
    let (root, path) = (normalize(root), normalize(path));
    root.as_os_str().eq_ignore_ascii_case(path.as_os_str()) || below(&root, &path).is_some()
}

impl Feature for Templates {
    fn requests<'a>(&'a self, _caller: Caller, router: &mut Router<'a>) {
        let shared = || Arc::clone(&self.shared);
        let changes = &self.changes;
        router
            .handle_blocking::<ListTemplates, _>(move |()| {
                let shared = shared();
                move || Ok(list_templates(&shared.dir))
            })
            .handle_blocking::<PreviewTemplate, _>(move |request| {
                let shared = shared();
                move || {
                    Ok(preview_template(
                        &shared.dir,
                        &request.template,
                        request.mode,
                    ))
                }
            })
            .handle_blocking::<ReadTemplateDetail, _>(move |template| {
                let shared = shared();
                move || Ok(read_template_detail(&shared.dir, &template.template))
            })
            .handle_ordered::<CreateTemplate, _>(changes, move |request| {
                let shared = shared();
                move || {
                    let store = shared.hosted.ledger().store();
                    Ok(create_template(store.connection(), &shared.dir, &request))
                }
            })
            .handle_ordered::<RenameTemplate, _>(changes, move |request| {
                let shared = shared();
                move || Ok(rename_template(&shared.dir, &request))
            })
            .handle_ordered::<DeleteTemplate, _>(changes, move |template| {
                let shared = shared();
                move || Ok(delete_template(&shared.dir, &template.template))
            })
            .handle_ordered::<WriteTemplateMetadata, _>(changes, move |request| {
                let shared = shared();
                move || {
                    let store = shared.hosted.ledger().store();
                    Ok(write_template_metadata(
                        store.connection(),
                        &shared.dir,
                        &request,
                    ))
                }
            })
            .handle_ordered::<SubstituteTemplateFile, _>(changes, move |request| {
                let shared = shared();
                move || Ok(make_substitutable(&shared.dir, &request))
            })
            .handle_ordered::<ImportIntoTemplate, _>(changes, move |request| {
                let shared = shared();
                move || Ok(shared.import(&request))
            })
            .handle_blocking::<PreviewFolderTemplate, _>(|request| {
                move || Ok(preview_folder_as_template(&request.dir, request.kind))
            })
            .handle_ordered::<SaveFolderAsTemplate, _>(changes, move |request| {
                let shared = shared();
                move || {
                    let store = shared.hosted.ledger().store();
                    Ok(save_folder_as_template(
                        store.connection(),
                        &shared.dir,
                        &request,
                    ))
                }
            })
            .handle_ordered::<CreateWorkspace, _>(changes, move |request| {
                let shared = shared();
                move || shared.workspace(&request)
            });
    }
}

#[cfg(test)]
mod tests;
