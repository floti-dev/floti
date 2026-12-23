//! What a host says of its sessions, as the watch needs it. Each payload is
//! read for these fields alone, so what a newer host adds changes nothing.

use floti_protocol::Payload;
use floti_protocol::channel::from_payload;
use serde::Deserialize;
use serde::de::IgnoredAny;

use super::rules::{Doing, Session};
use super::words;

/// Of `session:list`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    id: u64,
    name: String,
    label: Option<String>,
    title: Option<String>,
    cwd: String,
    parent_id: Option<u64>,
    command: Option<String>,
    #[serde(default)]
    kept: bool,
}

/// Of `session:activity`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Activity {
    id: u64,
    activity: Option<String>,
    waiting_for: Option<String>,
    prompt: Option<Prompt>,
}

#[derive(Debug, Deserialize)]
pub(super) struct Prompt {
    pub id: String,
    pub action: String,
    pub text: String,
    pub edits: Option<Vec<IgnoredAny>>,
}

/// Of `sessions:overview`.
#[derive(Debug, Deserialize)]
struct Overview {
    sessions: Vec<Live>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Live {
    host_session_id: Option<u64>,
    activity: Option<String>,
    status_since_ms: Option<u64>,
}

/// What a host has said on one connection. Each part is `None` until it has.
#[derive(Debug, Default)]
pub(super) struct View {
    records: Option<Vec<Record>>,
    activity: Option<Vec<Activity>>,
    live: Option<Vec<Live>>,
}

impl View {
    /// What cannot be read leaves what was said before.
    pub fn listed(&mut self, list: &Payload) {
        if let Ok(records) = from_payload(list) {
            self.records = Some(records);
        }
    }

    pub fn has_list(&self) -> bool {
        self.records.is_some()
    }

    /// Whether the list is worth asking for again, for the name of what a
    /// person may now be told of.
    pub fn active(&mut self, activity: &Payload) -> bool {
        let Ok(now) = from_payload::<Vec<Activity>>(activity) else {
            return false;
        };
        let before = self.activity.replace(now).unwrap_or_default();
        let news = |now: &Activity| {
            let was = before.iter().find(|each| each.id == now.id);
            matches!(now.activity.as_deref(), Some("waiting" | "idle"))
                && was.is_none_or(|was| was.activity != now.activity)
        };
        self.activity.iter().flatten().any(news) || self.misses_one()
    }

    pub fn overview(&mut self, overview: &Payload) {
        if let Ok(Overview { sessions }) = from_payload(overview) {
            self.live = Some(sessions);
        }
    }

    /// The host does not serve a channel: it says nothing there.
    pub fn no_activity(&mut self) {
        self.activity = Some(Vec::new());
    }

    pub fn no_overview(&mut self) {
        self.live = Some(Vec::new());
    }

    /// Whether a session does something that the list does not have yet.
    fn misses_one(&self) -> bool {
        let (Some(records), Some(activity)) = (&self.records, &self.activity) else {
            return false;
        };
        let listed = |id| records.iter().any(|record| record.id == id);
        activity.iter().any(|each| !listed(each.id))
    }

    /// Its sessions, once it has said everything there is to them. A command an
    /// agent runs is none, and neither is one that has ended.
    pub fn sessions(&self) -> Option<Vec<Session>> {
        let (records, activity, live) = (
            self.records.as_ref()?,
            self.activity.as_ref()?,
            self.live.as_ref()?,
        );
        let running = records
            .iter()
            .filter(|record| !record.kept && record.command.is_none());
        let sessions = running.map(|record| {
            let now = activity.iter().find(|each| each.id == record.id);
            let doing = now.and_then(|now| now.activity.as_deref());
            // An overview from before the change would time the state before it.
            let since = live
                .iter()
                .find(|each| each.host_session_id == Some(record.id))
                .filter(|status| status.activity.as_deref() == doing)
                .and_then(|status| status.status_since_ms);
            let own = record.parent_id.is_none();
            let title = record.title.as_ref().filter(|_| own);
            Session {
                id: record.id,
                name: (record.label.as_ref().or(title))
                    .unwrap_or(&record.name)
                    .clone(),
                folder: words::last_name(&record.cwd).to_owned(),
                own,
                doing: doing.and_then(doing_of),
                since,
                prompt: now
                    .and_then(|now| now.prompt.as_ref())
                    .map(|prompt| prompt.id.clone()),
                waits_on: words::waits_on(
                    now.and_then(|now| now.prompt.as_ref()),
                    now.and_then(|now| now.waiting_for.as_deref()),
                ),
            }
        });
        Some(sessions.collect())
    }
}

/// `shell` is a session that has handed back with work of its own still
/// running, so its turn has not ended.
fn doing_of(activity: &str) -> Option<Doing> {
    match activity {
        "busy" | "shell" => Some(Doing::Working),
        "waiting" => Some(Doing::Waiting),
        "idle" => Some(Doing::Idle),
        "error" => Some(Doing::Failing),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use floti_protocol::channel::to_payload;
    use serde_json::{Value, json};

    use super::*;

    fn view(records: Value, activity: Value, live: Value) -> View {
        let payload = |value: Value| to_payload(&value).unwrap();
        let mut view = View::default();
        view.listed(&payload(records));
        view.active(&payload(activity));
        view.overview(&payload(json!({ "readAtMs": 9, "sessions": live })));
        view
    }

    fn record(id: u64, more: Value) -> Value {
        let mut record = json!({ "id": id, "name": "s", "label": null, "cwd": r"C:\work\shop" });
        let more = more.as_object().unwrap().clone();
        record.as_object_mut().unwrap().extend(more);
        record
    }

    #[test]
    fn a_session_has_the_name_its_page_has_and_its_folders() {
        let named = |more| {
            let view = view(json!([record(1, more)]), json!([]), json!([]));
            view.sessions().unwrap().remove(0).name
        };
        assert_eq!(named(json!({})), "s");
        assert_eq!(named(json!({ "title": "Fix it" })), "Fix it");
        assert_eq!(named(json!({ "title": "Fix it", "label": "mine" })), "mine");
        assert_eq!(named(json!({ "title": "Fix it", "parentId": 9 })), "s");
        let view = view(json!([record(1, json!({}))]), json!([]), json!([]));
        assert_eq!(view.sessions().unwrap()[0].folder, "shop");
    }

    #[test]
    fn commands_and_children_kept_for_later_are_no_sessions() {
        let view = view(
            json!([
                record(1, json!({ "command": "pnpm test" })),
                record(2, json!({ "kept": true }))
            ]),
            json!([]),
            json!([]),
        );
        assert_eq!(view.sessions(), Some(Vec::new()));
    }

    #[test]
    fn a_time_is_only_of_the_state_the_session_is_in_and_what_is_new_is_left_out() {
        let active = json!([
            { "id": 1, "activity": "shell", "conversationId": "c", "new": [1] },
            { "id": 2, "activity": "pondering" },
            { "id": 3, "activity": "idle" },
        ]);
        let live = json!([
            { "hostSessionId": 1, "activity": "busy", "statusSinceMs": 5 },
            { "hostSessionId": 3, "activity": "idle", "statusSinceMs": 7 },
            { "hostSessionId": null, "activity": "idle", "statusSinceMs": 8 },
        ]);
        let records = json!([
            record(1, json!({})),
            record(2, json!({})),
            record(3, json!({}))
        ]);
        let sessions = view(records, active, live).sessions().unwrap();
        let seen: Vec<_> = sessions
            .iter()
            .map(|each| (each.doing, each.since))
            .collect();
        assert_eq!(
            seen,
            [
                (Some(Doing::Working), None),
                (None, None),
                (Some(Doing::Idle), Some(7)),
            ]
        );
    }

    #[test]
    fn the_list_is_asked_for_again_when_there_may_be_something_to_tell() {
        let mut view = view(json!([record(1, json!({}))]), json!([]), json!([]));
        let mut asks = |id: u64, activity| {
            view.active(&to_payload(&json!([{ "id": id, "activity": activity }])).unwrap())
        };
        assert!(!asks(1, "busy"));
        assert!(asks(1, "idle") && !asks(1, "idle"));
        assert!(asks(1, "waiting") && !asks(1, "busy"));
        assert!(asks(2, "busy"));
    }

    #[test]
    fn nothing_is_known_until_the_host_has_said_all_of_it() {
        let mut view = View::default();
        view.active(&to_payload(&json!([{ "id": 4, "activity": "idle" }])).unwrap());
        view.no_overview();
        assert!(view.sessions().is_none() && !view.misses_one());
        view.listed(&to_payload(&json!([record(1, json!({}))])).unwrap());
        assert!(view.sessions().is_some() && view.misses_one());
    }
}
