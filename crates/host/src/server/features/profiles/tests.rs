//! `profile:*` and `profiles:changed` as a client's requests reach them:
//! through the router and the event channels of a host's features.

use std::sync::{Arc, Mutex};

use floti_protocol::channel::{RequestChannel, Router, from_payload, to_payload};
use floti_protocol::channels::common::PermissionMode;
use floti_protocol::channels::sessions::ImportProfileResult;
use floti_protocol::channels::sessions::{
    EffortLevel, PinProfilesRequest, Profile, ProfileDelete, ProfileDeleted, ProfileDocument,
    ProfileDraft, ProfileExport, ProfileImport, ProfileList, ProfilePin, ProfileRef,
    ProfileRestore, ProfileSave, SaveProfileRequest, SaveProfileResult,
};
use floti_protocol::channels::workspace::AppMode;
use floti_protocol::message::Request;
use floti_protocol::{CapabilitySet, Message};
use tokio::sync::broadcast;

use super::super::blocking::answered;
use super::super::{Caller, Features};
use crate::agent::AgentBackend;
use crate::server::events::{Publication, Start};
use crate::server::hosted::Hosted;
use crate::server::{CATALOGUE, HostRun};
use crate::session::ClientId;
use crate::store::Store;
use crate::testkit::{FakeAgent, TestDirs};

struct World {
    features: Features,
    /// Last: fields drop in order, and the folder goes only once nothing in it is open.
    dirs: TestDirs,
}

impl World {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let backends: Vec<Arc<dyn AgentBackend>> = vec![Arc::new(
            FakeAgent::new("fake agent", &dirs).backend(Vec::<String>::new()),
        )];
        let store = Arc::new(Mutex::new(Store::open(&dirs.data).unwrap()));
        let hosted =
            Arc::new(Hosted::new(store, dirs.data.clone(), backends, Vec::new(), None).unwrap());
        let features = Features::new(
            hosted,
            dirs.folders(),
            HostRun {
                mode: AppMode::Dev,
                home: Some(dirs.home.clone()),
                node: None,
                desktop: false,
                keeper: None,
                wsl: None,
                config_read_only: false,
                updates: None,
                tailscale: Default::default(),
            },
        )
        .unwrap();
        Self { features, dirs }
    }

    fn ask<C: RequestChannel>(&self, request: &C::Request) -> Result<C::Response, String> {
        self.ask_as::<C>(Caller::new(ClientId(1)), request)
    }

    /// `request` from `caller`, a client speaking its own protocol version.
    fn ask_as<C: RequestChannel>(
        &self,
        caller: Caller,
        request: &C::Request,
    ) -> Result<C::Response, String> {
        let mut router = Router::new(&CATALOGUE, CapabilitySet::default());
        self.features.requests(caller, &mut router);
        let answer = answered(router.route(&Request {
            id: 7,
            channel: C::NAME.to_owned(),
            payload: to_payload(request).unwrap(),
        }));
        match answer {
            Message::Response(response) => Ok(from_payload(&response.payload).unwrap()),
            Message::Error(error) => Err(error.message),
            other => panic!("`{}` answered {other:?}", C::NAME),
        }
    }

    fn snapshot(&self) -> Vec<Profile> {
        match self.features.events().start("profiles:changed", None) {
            Some(Start::Snapshot { state, .. }) => from_payload(&state).unwrap(),
            _ => panic!("profiles:changed starts with its state"),
        }
    }

    fn listen(&self, client: u64) -> broadcast::Receiver<Publication> {
        self.features.events().listen(ClientId(client))
    }

    fn draft(&self, name: &str) -> ProfileDraft {
        let root = self.dirs.root().join("hub");
        ProfileDraft {
            name: name.into(),
            root: root.display().to_string(),
            overlays: vec![root.join("repos").join("tools").display().to_string()],
            access: Vec::new(),
            model: Some("sonnet".into()),
            effort: Some(EffortLevel::new("medium")),
            permission_mode: Some(PermissionMode::Plan),
            agent: None,
            mcp: Vec::new(),
            opening_prompt: Some("/recap".into()),
            pinned_order: None,
            session_agents: None,
            remote_control: None,
            backend: None,
            models: None,
            efforts: None,
        }
    }

    fn save(&self, name: &str) -> SaveProfileResult {
        self.ask::<ProfileSave>(&SaveProfileRequest {
            id: None,
            draft: self.draft(name),
        })
        .unwrap()
    }
}

/// Every list published on `profiles:changed` since the last call, by name.
fn heard(listener: &mut broadcast::Receiver<Publication>) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    while let Ok(publication) = listener.try_recv() {
        if publication.channel == "profiles:changed" {
            let listed: Vec<Profile> = from_payload(&publication.payload).unwrap();
            out.push(listed.into_iter().map(|profile| profile.name).collect());
        }
    }
    out
}

fn names(listed: &[Profile]) -> Vec<String> {
    listed.iter().map(|profile| profile.name.clone()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn every_subscriber_to_profile_changes_gets_the_whole_list_after_each_change() {
    let world = World::new();
    assert_eq!(world.snapshot(), Vec::<Profile>::new());
    let mut first = world.listen(1);
    let mut second = world.listen(2);

    let alpha = world.save("Alpha").profile.unwrap();
    let beta = world.save("Beta").profile.unwrap();
    let pinned = world
        .ask::<ProfilePin>(&PinProfilesRequest {
            ids: vec![beta.id, alpha.id],
        })
        .unwrap();
    assert_eq!(names(&pinned), ["Beta", "Alpha"]);
    let deleted: ProfileDeleted = world
        .ask::<ProfileDelete>(&ProfileRef { id: alpha.id })
        .unwrap();
    assert!(deleted.deleted);

    let expected = vec![
        vec!["Alpha".to_owned()],
        vec!["Alpha".to_owned(), "Beta".to_owned()],
        vec!["Beta".to_owned(), "Alpha".to_owned()],
        vec!["Beta".to_owned()],
    ];
    assert_eq!(heard(&mut first), expected);
    assert_eq!(heard(&mut second), expected);
    assert_eq!(names(&world.snapshot()), ["Beta"]);
    assert_eq!(names(&world.ask::<ProfileList>(&()).unwrap()), ["Beta"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_save_or_a_delete_of_nothing_changes_nothing_and_tells_nobody() {
    let world = World::new();
    world.save("hub dev");
    let mut listener = world.listen(1);

    let clash = world.save("HUB DEV");
    assert_eq!(clash.profile, None);
    assert_eq!(
        clash.problems,
        ["A profile named \u{201c}hub dev\u{201d} already exists."]
    );
    let invalid = world.save("  ");
    assert_eq!(invalid.problems, ["A profile needs a name."]);
    let deleted: ProfileDeleted = world.ask::<ProfileDelete>(&ProfileRef { id: 99 }).unwrap();
    assert!(!deleted.deleted);

    assert_eq!(heard(&mut listener), Vec::<Vec<String>>::new());
    assert_eq!(names(&world.snapshot()), ["hub dev"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_export_is_the_profiles_yaml_document_and_an_import_is_validated_before_it_is_saved() {
    let world = World::new();
    let saved = world.save("Acme cloud sync").profile.unwrap();
    let document: ProfileDocument = world
        .ask::<ProfileExport>(&ProfileRef { id: saved.id })
        .unwrap();
    assert_eq!(document.file_name, "acme-cloud-sync.floti-profile.yaml");
    assert!(
        document.yaml.contains("name: Acme cloud sync"),
        "{}",
        document.yaml
    );
    assert!(document.yaml.contains("- repos/tools"), "{}", document.yaml);
    assert!(
        document.yaml.contains("permission_mode: plan"),
        "{}",
        document.yaml
    );

    let mut listener = world.listen(1);
    let refused: ImportProfileResult = world
        .ask::<ProfileImport>(&ProfileDocument {
            file_name: "list.yaml".into(),
            yaml: "- a\n- b\n".into(),
        })
        .unwrap();
    assert_eq!(refused.profile, None);
    assert_eq!(
        refused.error.as_deref(),
        Some("list.yaml: A profile file must be a YAML mapping.")
    );
    assert_eq!(heard(&mut listener), Vec::<Vec<String>>::new());

    let imported: ImportProfileResult = world.ask::<ProfileImport>(&document).unwrap();
    let profile = imported.profile.unwrap();
    assert_eq!(imported.renamed_to.as_deref(), Some("Acme cloud sync (2)"));
    assert_eq!(profile.overlays, saved.overlays);
    assert_eq!(profile.root, saved.root);
    assert_eq!(
        heard(&mut listener),
        [vec![
            "Acme cloud sync".to_owned(),
            "Acme cloud sync (2)".to_owned()
        ]]
    );

    assert_eq!(
        world.ask::<ProfileExport>(&ProfileRef { id: 404 }),
        Err("That profile no longer exists.".to_owned())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_an_agent_saves_or_deletes_stands_once_it_is_seen_and_is_as_it_was_where_it_is_not() {
    let world = World::new();
    let profiles = world.features.profiles();
    let mut heard_by = world.listen(1);
    let unseen = || Err("Nobody saw it.".to_owned());

    let (made, before) = profiles
        .save(
            "Night",
            |stored| {
                assert!(stored.is_none());
                Ok(world.draft("Night"))
            },
            |_, _| Ok(()),
        )
        .unwrap();
    assert!(before.is_none());
    assert_eq!(heard(&mut heard_by), [["Night"]]);
    world
        .ask::<ProfilePin>(&PinProfilesRequest { ids: vec![made.id] })
        .unwrap();
    let kept = world.snapshot();

    let changed = |stored: Option<&Profile>| {
        assert_eq!(stored, kept.first());
        Ok(ProfileDraft {
            opening_prompt: None,
            ..world.draft("Night")
        })
    };
    assert_eq!(
        profiles.save("night", changed, |now, before| {
            assert_eq!(now.opening_prompt, None);
            assert_eq!(before, kept.first());
            // The user unpins it meanwhile, and that stays.
            world
                .ask::<ProfilePin>(&PinProfilesRequest { ids: Vec::new() })
                .unwrap();
            unseen()
        }),
        Err("Nobody saw it.".to_owned())
    );
    assert_eq!(
        profiles.save("Day", |_| Ok(world.draft("Day")), |_, _| unseen()),
        Err("Nobody saw it.".to_owned())
    );
    let unpinned = world.snapshot();
    assert!(profiles.delete("Night", |_| Ok(()), |_| unseen()).is_err());
    let now = world.snapshot();
    assert_eq!(now, unpinned, "the same profile, with its id and times");
    let facts = |listed: &[Profile]| {
        listed
            .iter()
            .map(|each| (each.id, each.name.clone(), each.opening_prompt.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(facts(&now), facts(&kept));
    assert_eq!(now[0].pinned_order, None);

    // One the user saves while the window is asked is theirs.
    let theirs = |id| {
        world
            .ask::<ProfileSave>(&SaveProfileRequest {
                id: Some(id),
                draft: ProfileDraft {
                    opening_prompt: Some("theirs".into()),
                    ..world.draft("Night")
                },
            })
            .unwrap()
            .profile
            .unwrap()
    };
    let refused = profiles.save(
        "Night",
        |_| Ok(world.draft("Night")),
        |saved, _| {
            // Until the clock's stamp is another one.
            while theirs(saved.id).updated_at == saved.updated_at {}
            unseen()
        },
    );
    assert!(refused.is_err());
    assert_eq!(
        world.snapshot()[0].opening_prompt.as_deref(),
        Some("theirs")
    );

    let no = profiles.delete("Night", |_| Err("Not that one.".to_owned()), |_| Ok(()));
    assert_eq!(no, Err("Not that one.".to_owned()));
    assert!(profiles.delete("Gone", |_| Ok(()), |_| Ok(())).is_err());
    assert_eq!(
        profiles.delete("Night", |_| Ok(()), |_| Ok(())),
        Ok("Night".to_owned())
    );
    assert!(world.snapshot().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deleted_profile_is_restored_as_it_was_under_its_id_and_every_subscriber_hears_it() {
    let world = World::new();
    let night = world.save("Night").profile.unwrap();
    let deleted = |id| {
        let deleted = world.ask::<ProfileDelete>(&ProfileRef { id }).unwrap();
        assert!(deleted.deleted);
    };
    deleted(night.id);
    let day = world.save("Day").profile.unwrap();
    let mut listener = world.listen(1);

    let back = world.ask::<ProfileRestore>(&night).unwrap();
    assert_eq!(back.profile.as_ref(), Some(&night));
    assert_eq!(heard(&mut listener), [["Day", "Night"]]);

    // Not over one that is there, one with its name, or as one there never was.
    deleted(night.id);
    world.save("NIGHT");
    for (profile, why) in [
        (&day, "there already"),
        (&night, "already exists"),
        (
            &Profile {
                id: 99,
                name: "Never".into(),
                ..night.clone()
            },
            "no such profile",
        ),
    ] {
        let refused = world.ask::<ProfileRestore>(profile).unwrap();
        assert_eq!(refused.profile, None);
        assert!(refused.problems[0].contains(why), "{refused:?}");
    }
    assert_eq!(names(&world.snapshot()), ["Day", "NIGHT"]);
}
