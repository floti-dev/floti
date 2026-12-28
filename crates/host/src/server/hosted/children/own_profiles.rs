//! Profiles an agent makes, changes or deletes for its user: `profiles`.
//!
//! **No profile gives more than its writer has** ([`judged`]). A session
//! started with it runs in its mode, so an agent saves only one whose mode it
//! could start a session in itself, by the same function ([`capped_mode`]),
//! and one whose sessions may start agents only where its own may. A choice a
//! profile leaves out is judged as what it leaves out: with no mode its
//! sessions run in what the user's settings give, which may be more.
//!
//! What only the user sets is not taken here and stays as it is: the agent the
//! profile starts as, its MCP servers and Remote Control.

use std::path::{Path, PathBuf};

use floti_protocol::BackendId;
use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::sessions::{EffortLevel, Profile, ProfileDraft};
use serde::Deserialize;

use super::own::capped_mode;
use super::rows;
use crate::server::floti_agents::FAMILY;
use crate::server::hosted::Hosted;
use crate::server::records;
use crate::session::SessionId;
use crate::workspace::profiles::profile_draft;
use crate::workspace::settings;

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
}

/// What the agent that writes a profile has itself.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Writer {
    /// The mode it was launched in, or `None` for the user's own settings.
    pub mode: Option<PermissionMode>,
    /// Its session may start agents.
    pub agents: bool,
}

impl Writer {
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
    folder: impl Fn(&str) -> Result<PathBuf, String>,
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
            session_agents: (!writer.agents).then_some(false),
            remote_control: None,
            backend: None,
            models: None,
            efforts: None,
        },
    };
    let whole = |path: &String| folder(path).map(|path| path.display().to_string());
    if let Some(root) = &wish.folder {
        draft.root = whole(root)?;
    }
    if let Some(overlays) = &wish.overlays {
        draft.overlays = overlays.iter().map(whole).collect::<Result<_, _>>()?;
    }
    if let Some(access) = &wish.access {
        draft.access = access.iter().map(whole).collect::<Result<_, _>>()?;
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
    match wish.agents {
        Some(false) => draft.session_agents = Some(false),
        Some(true) if draft.session_agents == Some(false) => {
            return Err(format!(
                "Only the user lets {}'s sessions start agents again.",
                draft.name
            ));
        }
        Some(true) | None => {}
    }
    if !writer.agents && draft.session_agents != Some(false) {
        return Err(format!(
            "{}'s sessions could start agents, and yours may not. Give agents: false.",
            draft.name
        ));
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

/// Whether an agent may delete `profile`, or the sentence saying why not: one
/// that keeps its sessions from starting agents is a limit the user set.
pub(crate) fn may_delete(profile: &Profile) -> Result<(), String> {
    if profile.session_agents == Some(false) {
        return Err(format!(
            "{} keeps its sessions from starting agents, so only the user deletes it.",
            profile.name
        ));
    }
    Ok(())
}

impl Hosted {
    /// What the agent of session `me` has, for a profile it writes. Blocking.
    pub(crate) fn writer_of(&self, me: SessionId) -> Result<Writer, String> {
        let facts = self.may_start_for_user(me)?;
        Ok(Writer {
            mode: facts.permission_mode,
            agents: self.has_agents(me)?,
        })
    }

    /// Whether session `me` was given the agents tools, and they are on.
    pub(super) fn has_agents(&self, me: SessionId) -> Result<bool, String> {
        let store = self.ledger.store();
        let on = settings::read(store.connection())
            .map_err(|err| err.to_string())?
            .session_agents;
        Ok(on
            && records::kept_agent_tools(&store, me)
                .map_err(|err| err.to_string())?
                .is_some_and(|kept| kept.families.iter().any(|family| family == FAMILY)))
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
    use PermissionMode::{AcceptEdits, Auto, BypassPermissions, DontAsk, Manual, Plan};

    const EVERY: [PermissionMode; 6] =
        [Plan, DontAsk, Manual, AcceptEdits, Auto, BypassPermissions];

    fn writer(mode: Option<PermissionMode>) -> Writer {
        Writer { mode, agents: true }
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
        judged(wish, stored, writer, |path| Ok(PathBuf::from(path)))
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
            mcp: vec!["/work/mcp.json".to_owned()],
            opening_prompt: None,
            pinned_order: Some(1),
            created_at: String::new(),
            updated_at: String::new(),
            session_agents: agents,
            remote_control: Some(true),
            backend: None,
            models: [("codex".to_owned(), "gpt".to_owned())].into(),
            efforts: Default::default(),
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
    fn a_profile_starts_agents_only_where_its_writer_may_and_a_users_no_stays() {
        let none = Writer {
            mode: None,
            agents: false,
        };
        let new = ProfileWish {
            folder: Some("/work".to_owned()),
            ..wish("New")
        };
        assert_eq!(asked(&new, None, none).unwrap().session_agents, Some(false));
        assert!(asked(&wish("Release"), Some(&stored(None, None)), none).is_err());
        let off = stored(None, Some(false));
        let on = ProfileWish {
            agents: Some(true),
            ..wish("Release")
        };
        assert!(asked(&on, Some(&off), writer(None)).is_err());
        assert_eq!(
            asked(&wish("Release"), Some(&off), writer(None))
                .unwrap()
                .session_agents,
            Some(false)
        );
        assert!(may_delete(&off).is_err());
        assert!(may_delete(&stored(None, None)).is_ok());
    }

    #[test]
    fn a_change_leaves_what_it_does_not_name_and_what_only_the_user_sets() {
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
        assert_eq!(draft.pinned_order, Some(1));
        assert_eq!(draft.opening_prompt, None);
        let models = draft.models.unwrap();
        assert_eq!(models["codex"], "gpt");
        assert_eq!(models["claude-code"], "opus");
        assert!(asked(&wish("New"), None, writer(None)).is_err());
        // What only the user sets is no choice here.
        for key in ["agent", "mcp", "remoteControl"] {
            let given = serde_json::json!({ "name": "Release", key: "x" });
            assert!(
                serde_json::from_value::<ProfileWish>(given).is_err(),
                "{key}"
            );
        }
    }
}
