//! Profiles an agent makes, changes or deletes for its user: `profiles`.
//!
//! **No profile gives more than its writer has** ([`judged`]). A session
//! started with it runs in its mode, so an agent saves only one whose mode it
//! could start a session in itself, by the same function ([`capped_mode`]). A
//! mode a profile leaves out is judged as what it leaves out: its sessions run
//! in what the user's settings give, which may be more. One that starts an
//! agent runs in the mode that agent's file names when the profile names none,
//! so a writer launched in no mode saves such a profile in the mode it is in
//! itself. Everything else a profile holds is saved as the user's own Save
//! would.

use std::path::{Path, PathBuf};

use floti_protocol::BackendId;
use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::sessions::{EffortLevel, Profile, ProfileDraft};
use serde::Deserialize;

use super::own::capped_mode;
use super::rows;
use crate::server::hosted::Hosted;
use crate::server::records;
use crate::session::SessionId;
use crate::workspace::profiles::profile_draft;

/// A profile as an agent gives it: what it leaves out stays, or is not set in
/// a new one.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProfileWish {
    pub name: String,
    pub folder: Option<String>,
    pub mode: Option<PermissionMode>,
    pub backend: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub prompt: Option<String>,
    pub overlays: Option<Vec<String>>,
    pub access: Option<Vec<String>>,
    pub agents: Option<bool>,
    /// The agent its sessions start as, or an empty name for none.
    pub agent: Option<String>,
    /// The MCP servers its sessions get, by name.
    pub mcp: Option<Vec<String>>,
    pub remote_control: Option<bool>,
    pub pi: Option<PiWish>,
}

/// Pi's options as an agent gives them: a list it leaves out stays.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PiWish {
    pub extensions: Option<Vec<String>>,
    pub tools: Option<Vec<String>>,
    pub models: Option<Vec<String>>,
}

/// What the agent that writes a profile has itself.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Writer {
    /// The mode it was launched in, or `None` for the user's own settings.
    pub mode: Option<PermissionMode>,
    /// The mode it is in now, where its agent said.
    pub now: Option<PermissionMode>,
}

impl Writer {
    /// The mode a session as wide as it is starts in: manual where nothing
    /// says what it is in.
    fn own_mode(self) -> PermissionMode {
        capped_mode(self.now, self.mode, |_| true).unwrap_or(PermissionMode::Manual)
    }

    /// Whether a session it starts could run in `mode`, or in what the user's
    /// settings give for none.
    fn may_give(self, mode: Option<PermissionMode>) -> bool {
        capped_mode(mode, self.mode, |_| true) == mode
    }
}

/// The draft `wish` makes of `stored` (none for a new profile), each folder
/// made whole by `folder`.
///
/// # Errors
///
/// A sentence naming what would give a session more than `writer` has, or
/// what is not one of its choices.
pub(crate) fn judged(
    wish: &ProfileWish,
    stored: Option<&Profile>,
    writer: Writer,
    folder: impl Fn(&str) -> PathBuf,
) -> Result<ProfileDraft, String> {
    let mut draft = match (stored, &wish.folder) {
        (Some(stored), _) => profile_draft(stored),
        (None, None) => {
            return Err(format!(
                "There is no profile named {}: give its folder to make one.",
                wish.name.trim()
            ));
        }
        (None, Some(_)) => ProfileDraft {
            name: wish.name.trim().to_owned(),
            root: String::new(),
            overlays: Vec::new(),
            access: Vec::new(),
            model: None,
            effort: None,
            permission_mode: capped_mode(None, writer.mode, |_| true),
            agent: None,
            mcp: Vec::new(),
            opening_prompt: None,
            pinned_order: None,
            session_agents: None,
            remote_control: None,
            backend: None,
            models: None,
            efforts: None,
            pi: None,
        },
    };
    let whole = |path: &String| folder(path).display().to_string();
    if let Some(root) = &wish.folder {
        draft.root = whole(root);
    }
    if let Some(overlays) = &wish.overlays {
        draft.overlays = overlays.iter().map(whole).collect();
    }
    if let Some(access) = &wish.access {
        draft.access = access.iter().map(whole).collect();
    }
    if let Some(mcp) = &wish.mcp {
        draft.mcp = mcp.iter().map(|name| name.trim().to_owned()).collect();
    }
    if let Some(agent) = &wish.agent {
        draft.agent = Some(agent.trim().to_owned()).filter(|agent| !agent.is_empty());
    }
    if wish.remote_control.is_some() {
        draft.remote_control = wish.remote_control;
    }
    if let Some(wish) = &wish.pi {
        let pi = draft.pi.get_or_insert_default();
        for (list, given) in [
            (&mut pi.extensions, &wish.extensions),
            (&mut pi.tools, &wish.tools),
            (&mut pi.models, &wish.models),
        ] {
            if let Some(given) = given {
                list.clone_from(given);
            }
        }
    }
    if let Some(agents) = wish.agents {
        draft.session_agents = (!agents).then_some(false);
    }
    if let Some(backend) = &wish.backend {
        draft.backend = Some(BackendId::new(backend.trim()));
    }
    if let Some(prompt) = &wish.prompt {
        draft.opening_prompt = Some(prompt.trim().to_owned()).filter(|prompt| !prompt.is_empty());
    }
    choose_model(&mut draft, wish)?;

    if wish.mode.is_some() {
        draft.permission_mode = wish.mode;
    }
    if !writer.may_give(draft.permission_mode) {
        return Err(match draft.permission_mode {
            Some(mode) => format!(
                "{} would run in {}, which is more than your own session's permission mode. Give a mode that is not.",
                draft.name,
                records::permission_mode_name(mode)
            ),
            None => format!(
                "{} names no permission mode, so it runs in what the user's settings give, which may be more than your own session's. Give a mode that is not.",
                draft.name
            ),
        });
    }
    // What a stored profile starts as is the user's until the wish changes it.
    let starts_anew = stored.is_none()
        || wish.agent.is_some()
        || wish.folder.is_some()
        || wish.overlays.is_some()
        || wish.backend.is_some();
    if starts_anew && draft.agent.is_some() && draft.permission_mode.is_none() {
        draft.permission_mode = Some(writer.own_mode());
    }
    Ok(draft)
}

/// The wish's model and effort, on the backend the draft names: the others
/// keep theirs.
fn choose_model(draft: &mut ProfileDraft, wish: &ProfileWish) -> Result<(), String> {
    use crate::workspace::profiles::choices::{own_backend, saved_choices};
    let (mut models, mut efforts) = saved_choices(draft, None);
    let own = own_backend(draft.backend.as_ref()).as_str().to_owned();
    if let Some(model) = &wish.model {
        models.retain(|backend, _| !backend.eq_ignore_ascii_case(&own));
        models.insert(own.clone(), model.trim().to_owned());
    }
    if let Some(effort) = &wish.effort {
        let level = EffortLevel::parse(effort)
            .ok_or_else(|| format!("`{effort}` is not an effort: it is one word, such as high."))?;
        efforts.retain(|backend, _| !backend.eq_ignore_ascii_case(&own));
        efforts.insert(own, level);
    }
    draft.models = Some(models);
    draft.efforts = Some(efforts);
    Ok(())
}

impl Hosted {
    /// What the agent of session `me` has, for a profile it writes. Blocking.
    pub(crate) fn writer_of(&self, me: SessionId) -> Result<Writer, String> {
        let facts = self.may_start_for_user(me)?;
        Ok(Writer {
            mode: facts.permission_mode,
            now: self.mode_now(me),
        })
    }

    /// Session `me`'s own folder, which the paths it gives are from.
    pub(crate) fn folder_of(&self, me: SessionId) -> Result<PathBuf, String> {
        rows::parent_facts(&self.ledger.store(), me)
            .map(|facts| Path::new(&facts.cwd).to_path_buf())
            .map_err(|err| err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use floti_protocol::channels::sessions::PiOptions;

    use PermissionMode::{AcceptEdits, Auto, BypassPermissions, DontAsk, Manual, Plan};

    const EVERY: [PermissionMode; 6] =
        [Plan, DontAsk, Manual, AcceptEdits, Auto, BypassPermissions];

    fn writer(mode: Option<PermissionMode>) -> Writer {
        Writer { mode, now: None }
    }

    fn wish(name: &str) -> ProfileWish {
        ProfileWish {
            name: name.to_owned(),
            ..ProfileWish::default()
        }
    }

    fn asked(
        wish: &ProfileWish,
        stored: Option<&Profile>,
        writer: Writer,
    ) -> Result<ProfileDraft, String> {
        judged(wish, stored, writer, |path| PathBuf::from(path))
    }

    fn stored(mode: Option<PermissionMode>, agents: Option<bool>) -> Profile {
        Profile {
            id: 3,
            name: "Release".to_owned(),
            root: "/work/app".to_owned(),
            overlays: Vec::new(),
            access: Vec::new(),
            model: None,
            effort: None,
            permission_mode: mode,
            agent: Some("reviewer".to_owned()),
            mcp: vec!["billing".to_owned()],
            opening_prompt: None,
            pinned_order: Some(1),
            created_at: String::new(),
            updated_at: String::new(),
            session_agents: agents,
            remote_control: Some(true),
            backend: None,
            models: [("codex".to_owned(), "gpt".to_owned())].into(),
            efforts: Default::default(),
            pi: Some(PiOptions {
                extensions: vec!["npm:pi-notes".to_owned()],
                tools: vec!["-bash".to_owned()],
                models: Vec::new(),
            }),
        }
    }

    #[test]
    fn no_profile_an_agent_saves_runs_in_more_than_its_own_mode() {
        for caller in EVERY {
            for given in EVERY {
                let new = ProfileWish {
                    folder: Some("/work".to_owned()),
                    mode: Some(given),
                    ..wish("New")
                };
                let kept = stored(Some(given), None);
                let may = writer(Some(caller)).may_give(Some(given));
                for draft in [
                    asked(&new, None, writer(Some(caller))),
                    // Changing something else in one that is above it is
                    // refused too.
                    asked(&wish("Release"), Some(&kept), writer(Some(caller))),
                ] {
                    assert_eq!(draft.is_ok(), may, "{caller:?} gives {given:?}");
                }
                assert_eq!(
                    may,
                    super::super::strictness(given) <= super::super::strictness(caller)
                );
            }
        }
    }

    #[test]
    fn a_mode_left_out_is_the_writers_own_and_one_a_profile_lacks_has_to_be_given() {
        let new = ProfileWish {
            folder: Some("/work".to_owned()),
            ..wish("New")
        };
        let made = asked(&new, None, writer(Some(Plan))).unwrap();
        assert_eq!(made.permission_mode, Some(Plan));
        let open = stored(None, None);
        let refused = asked(&wish("Release"), Some(&open), writer(Some(Plan))).unwrap_err();
        assert!(refused.contains("names no permission mode"), "{refused}");
        // One in the user's own settings gives those, and never bypass.
        assert!(asked(&wish("Release"), Some(&open), writer(None)).is_ok());
        let bypass = ProfileWish {
            mode: Some(BypassPermissions),
            ..wish("Release")
        };
        assert!(asked(&bypass, Some(&open), writer(None)).is_err());
    }

    #[test]
    fn a_profile_that_starts_an_agent_names_the_mode_its_writer_is_in() {
        let given = |save: serde_json::Value| serde_json::from_value::<ProfileWish>(save).unwrap();
        let new = given(serde_json::json!({
            "name": "New", "folder": "/work", "agent": "deployer",
        }));
        let taken = given(serde_json::json!({ "name": "Release", "agent": "deployer" }));
        let kept = stored(None, None);
        for (now, mode) in [
            (Some(Plan), Plan),
            (Some(AcceptEdits), AcceptEdits),
            // Bypass is given by none that was not launched in it.
            (Some(BypassPermissions), Manual),
            (None, Manual),
        ] {
            let writer = Writer { mode: None, now };
            for (wish, stored) in [(&new, None), (&taken, Some(&kept))] {
                let draft = asked(wish, stored, writer).unwrap();
                assert_eq!(draft.permission_mode, Some(mode), "{now:?}");
            }
            // Its own mode asked for by name is what it gets.
            let named = ProfileWish {
                mode: Some(Auto),
                ..new.clone()
            };
            let draft = asked(&named, None, writer).unwrap();
            assert_eq!(draft.permission_mode, Some(Auto));
            // What the user's own profile starts as stays, and one that
            // starts no agent runs in the user's settings.
            let prompt = given(serde_json::json!({ "name": "Release", "prompt": "Go" }));
            let draft = asked(&prompt, Some(&kept), writer).unwrap();
            assert_eq!(draft.permission_mode, None);
            let plain = given(serde_json::json!({ "name": "New", "folder": "/work" }));
            assert_eq!(asked(&plain, None, writer).unwrap().permission_mode, None);
        }
    }

    #[test]
    fn an_agent_sets_and_clears_every_choice_a_profile_has() {
        let given = |save: serde_json::Value| {
            serde_json::from_value::<ProfileWish>(save).expect("what a profile takes")
        };
        let off = stored(None, Some(false));
        let set = given(serde_json::json!({
            "name": "Release",
            "agents": true,
            "agent": "triage",
            "mcp": ["tickets"],
            "remote_control": false,
        }));
        let draft = asked(&set, Some(&off), writer(None)).unwrap();
        assert_eq!(draft.session_agents, None);
        assert_eq!(draft.agent.as_deref(), Some("triage"));
        assert_eq!(draft.mcp, ["tickets"]);
        assert_eq!(draft.remote_control, Some(false));

        let cleared = given(serde_json::json!({
            "name": "Release",
            "agents": false,
            "agent": "",
            "mcp": [],
        }));
        let draft = asked(&cleared, Some(&stored(None, None)), writer(None)).unwrap();
        assert_eq!(draft.session_agents, Some(false));
        assert_eq!((draft.agent, draft.mcp), (None, Vec::new()));
        // Left out, each stays.
        let same = asked(&wish("Release"), Some(&off), writer(None)).unwrap();
        assert_eq!(same.session_agents, Some(false));
    }

    #[test]
    fn an_agent_sets_pis_options_a_list_at_a_time_in_no_wider_mode_than_its_own() {
        let given = |save: serde_json::Value| serde_json::from_value::<ProfileWish>(save);
        let set = given(serde_json::json!({
            "name": "Release",
            "pi": { "tools": ["+grep"], "models": ["openai/*"] },
        }))
        .unwrap();
        let kept = stored(Some(Plan), None);
        let draft = asked(&set, Some(&kept), writer(Some(Plan))).unwrap();
        assert_eq!(
            draft.pi,
            Some(PiOptions {
                extensions: vec!["npm:pi-notes".to_owned()],
                tools: vec!["+grep".to_owned()],
                models: vec!["openai/*".to_owned()],
            })
        );
        assert_eq!(draft.permission_mode, Some(Plan));
        let wider = stored(Some(AcceptEdits), None);
        assert!(asked(&set, Some(&wider), writer(Some(Plan))).is_err());
        let odd = serde_json::json!({ "name": "Release", "pi": { "theme": "x" } });
        assert!(given(odd).is_err());
    }

    #[test]
    fn a_change_leaves_what_it_does_not_name() {
        let kept = stored(None, None);
        let change = ProfileWish {
            model: Some("opus".to_owned()),
            effort: Some("high".to_owned()),
            prompt: Some(" ".to_owned()),
            ..wish("Release")
        };
        let draft = asked(&change, Some(&kept), writer(None)).unwrap();
        assert_eq!(draft.root, kept.root);
        assert_eq!(draft.agent, kept.agent);
        assert_eq!(draft.mcp, kept.mcp);
        assert_eq!(draft.remote_control, Some(true));
        assert_eq!(draft.pi, kept.pi);
        assert_eq!(draft.pinned_order, Some(1));
        assert_eq!(draft.opening_prompt, None);
        let models = draft.models.unwrap();
        assert_eq!(models["codex"], "gpt");
        assert_eq!(models["claude-code"], "opus");
        assert!(asked(&wish("New"), None, writer(None)).is_err());
    }
}
