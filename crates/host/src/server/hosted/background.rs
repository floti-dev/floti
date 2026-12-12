//! Sessions an agent runs in the background (`claude --bg`), which its
//! records list with a job and no terminal: Open shows one in a session tab
//! running the agent's own attach, and Stop ends one through the agent's own
//! stop, with no window. Floti draws nothing of either; the agent's own TUI
//! is what the tab shows.
//!
//! Both act only on a job a live record of that backend names now, so a
//! client cannot have the host run the agent's commands on anything else.

use std::path::PathBuf;
use std::sync::Arc;

use floti_protocol::BackendId;
use floti_protocol::Knowable;
use floti_protocol::channels::common::SessionRecord;
use floti_protocol::channels::sessions::{BackgroundSessionRequest, OpenBackgroundRequest};

use super::children::commands::PLAIN_BACKEND;
use super::{Hosted, Plan};
use crate::agent::codex::ask::{self, Asked};
use crate::agent::{AgentBackend, AgentCommand, Composition, LiveRecord, PlainCommandBackend};
use crate::platform::launcher::{self, ProgramLauncher};
use crate::session::{ClientId, SessionOrigin, TermSize};

/// How long a stop may take before its tree is ended and it is called failed.
const STOP_WITHIN: std::time::Duration = std::time::Duration::from_secs(30);

impl Hosted {
    /// Background session `request.job_id` of `request.backend`, shown in a
    /// new session tab in the folder its record names, named as its record
    /// names it: the tab runs the agent's own attach and is a plain tab.
    pub fn open_background(
        &self,
        client: ClientId,
        request: OpenBackgroundRequest,
    ) -> Result<SessionRecord, String> {
        let (backend, record) = self.background_job(&request.backend, &request.job_id)?;
        let jobs = backend
            .background()
            .ok_or_else(|| no_background(backend.as_ref()))?;
        let AgentCommand { program, args, env } = jobs.attach(&request.job_id);
        let program = launcher::Native.resolve(&program, &args);
        let folder = record.cwd.as_deref().map(PathBuf::from).ok_or_else(|| {
            format!(
                "{} did not record the folder background session {} runs in, so it cannot be opened in a tab.",
                backend.name(),
                request.job_id
            )
        })?;
        let tab: Arc<dyn AgentBackend> = Arc::new(
            PlainCommandBackend::new(
                BackendId::new(PLAIN_BACKEND),
                backend.name(),
                program.program,
                program.args,
            )
            .with_env(env.into_iter().chain(program.env).collect()),
        );
        let name = record
            .name
            .clone()
            .unwrap_or_else(|| format!("background {}", request.job_id));
        let launched = self.run(
            Plan {
                backend: tab,
                folder: folder.clone(),
                name,
                prompt: None,
                composition: Composition::default(),
                resume: None,
                families_off: Vec::new(),
                origin: SessionOrigin {
                    project_path: self.known_project(&folder.display().to_string()),
                    ..SessionOrigin::default()
                },
            },
            TermSize::new(request.cols, request.rows),
            Some(client),
        )?;
        Ok(launched.session)
    }

    /// Ends background session `request.job_id` of `request.backend` through
    /// the agent's own stop, run with no window and bounded by
    /// [`STOP_WITHIN`]. Blocking: it waits for the stop to exit.
    pub fn stop_background(&self, request: &BackgroundSessionRequest) -> Result<(), String> {
        let (backend, _) = self.background_job(&request.backend, &request.job_id)?;
        let jobs = backend
            .background()
            .ok_or_else(|| no_background(backend.as_ref()))?;
        let AgentCommand { program, args, env } = jobs.stop(&request.job_id);
        let args: Vec<String> = args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        // `ask` runs an agent's command as the root of its own tree, with no
        // window and nothing on its input, and ends the tree past its bound.
        match ask::ask(&program, &args, &env, STOP_WITHIN) {
            Asked::Answered(answer) if answer.succeeded => Ok(()),
            Asked::Answered(answer) => {
                let said = [answer.stderr.trim(), answer.stdout.trim()]
                    .into_iter()
                    .find(|text| !text.is_empty())
                    .map_or_else(String::new, |text| format!(": {text}"));
                Err(format!(
                    "{} did not stop background session {}{said}",
                    backend.name(),
                    request.job_id
                ))
            }
            Asked::TimedOut => Err(format!(
                "{} did not finish stopping background session {} within {} seconds, so Floti ended the stop.",
                backend.name(),
                request.job_id,
                STOP_WITHIN.as_secs()
            )),
            Asked::NotStarted => Err(format!(
                "{} could not be started to stop background session {}.",
                backend.name(),
                request.job_id
            )),
        }
    }

    /// The backend `id` and its live record of background job `job`, or the
    /// sentence saying why there is none.
    fn background_job(
        &self,
        id: &BackendId,
        job: &str,
    ) -> Result<(Arc<dyn AgentBackend>, LiveRecord), String> {
        let backend = self.named_backend(id)?;
        if backend.background().is_none() {
            return Err(no_background(backend.as_ref()));
        }
        let records = match backend.status().map(|status| status.registry()) {
            Some(Knowable::Known(records)) => records,
            Some(Knowable::Unknown) | None => {
                return Err(format!(
                    "Floti could not read {}'s sessions, so it cannot reach background session {job}.",
                    backend.name()
                ));
            }
        };
        let record = records
            .into_iter()
            .find(|record| {
                record
                    .background
                    .as_ref()
                    .is_some_and(|background| background.job_id == job)
            })
            .ok_or_else(|| format!("Background session {job} is no longer running."))?;
        Ok((backend, record))
    }
}

fn no_background(backend: &dyn AgentBackend) -> String {
    format!("{} runs no sessions in the background.", backend.name())
}
