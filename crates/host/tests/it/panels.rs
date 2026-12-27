//! Panels and groups through a running host: two clients see the same ones
//! and each other's changes, and a session has its own again once it is
//! brought back.

use std::path::Path;
use std::sync::Arc;

use floti_host::agent::AgentBackend;
use floti_host::fake_agent;
use floti_host::platform::socket::Endpoint;
use floti_host::server::{HostConfig, HostRun};
use floti_host::testkit::{FakeAgent, RunningHost, TestClient, TestDirs};
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::channels::panels::{
    GroupAddRequest, GroupRequest, GroupsAdd, GroupsRemove, KeptGroups, KeptPanel, KeptPanels,
    PanelAddRequest, PanelOwner, PanelRequest, PanelShows, PanelsAdd, PanelsKeep, PanelsRemove,
};
use floti_protocol::channels::sessions::{
    PlainTerminal, PtermClose, PtermCloseRequest, PtermOpen, PtermOpenRequest,
    RestoreSessionsRequest, SessionList, SessionRestore, SessionStart, SessionToRestore,
    StartSessionRequest,
};

const PANELS: u64 = 31;
const GROUPS: u64 = 32;
const TERMINALS: u64 = 33;

fn config(dirs: &TestDirs, endpoint: &Endpoint, agent: &FakeAgent) -> HostConfig {
    HostConfig {
        run: HostRun::default(),
        folders: dirs.folders(),
        endpoint: endpoint.clone(),
        backends: vec![Arc::new(agent.backend(Vec::<&str>::new())) as Arc<dyn AgentBackend>],
        inherited_env: std::env::vars_os().collect(),
    }
}

/// The panels listed for `owner`, or `None` when the list does not name it.
fn of<'a>(list: &'a KeptPanels, owner: &PanelOwner) -> Option<&'a [KeptPanel]> {
    let found = list.owners.iter().find(|listed| listed.owner == *owner);
    found.map(|listed| listed.panels.as_slice())
}

/// A client that follows both lists, once `owner` is in the panels'.
async fn follower(endpoint: &Endpoint, owner: &PanelOwner) -> TestClient {
    let mut client = TestClient::connect(endpoint, &["terminal"]).await;
    client
        .state_on(PANELS, "panels:list", "the session", |list: &KeptPanels| {
            of(list, owner).is_some()
        })
        .await;
    client
        .state_on(GROUPS, "groups:list", "the groups", |_: &KeptGroups| true)
        .await;
    client
}

/// The panels of `owner` as `client` hears of them, once `wanted` takes them.
async fn hears(
    client: &mut TestClient,
    owner: &PanelOwner,
    what: &str,
    wanted: impl Fn(&[KeptPanel]) -> bool,
) -> Vec<KeptPanel> {
    let list: KeptPanels = client
        .event_on(PANELS, what, |list| of(list, owner).is_some_and(&wanted))
        .await;
    of(&list, owner).unwrap().to_vec()
}

async fn add(client: &mut TestClient, owner: &PanelOwner, shows: PanelShows) -> KeptPanel {
    client
        .request::<PanelsAdd>(&PanelAddRequest {
            owner: owner.clone(),
            shows,
            maker: None,
            kept: false,
            replaces: None,
        })
        .await
        .expect("the panel is added")
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn two_clients_see_each_others_panels_and_groups_and_a_restored_session_has_its_own_again() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let folder = dirs.folder("a project");
    let endpoint = dirs.endpoint();
    let host = RunningHost::start(config(&dirs, &endpoint, &agent));
    let mut starter = TestClient::connect(&endpoint, &["terminal"]).await;
    let session = starter
        .request::<SessionStart>(&StartSessionRequest {
            cwd: text(&folder),
            cols: 80,
            rows: 24,
            ..StartSessionRequest::default()
        })
        .await
        .expect("start a session");
    let thread = session.thread.clone().expect("it has a lasting id");
    let lead = PanelOwner::Session {
        session: thread.clone(),
    };
    let mut one = follower(&endpoint, &lead).await;
    let mut two = follower(&endpoint, &lead).await;

    // What either does, both hear.
    let notes = PanelShows::File {
        path: text(&folder.join("notes.md")),
    };
    let file = add(&mut one, &lead, notes.clone()).await;
    for client in [&mut one, &mut two] {
        let heard = hears(client, &lead, "the file", |panels| !panels.is_empty()).await;
        assert_eq!(heard, std::slice::from_ref(&file));
    }
    two.request::<PanelsKeep>(&PanelRequest { panel: file.id })
        .await
        .unwrap();
    hears(&mut one, &lead, "it to be kept", |panels| panels[0].kept).await;

    // A terminal's panel goes when it ends.
    let opened = one
        .request::<PtermOpen>(&PtermOpenRequest {
            path: text(&folder),
            cols: 80,
            rows: 24,
            shell: None,
            separate: false,
        })
        .await
        .unwrap();
    let terminals: Vec<PlainTerminal> = one
        .state_on(
            TERMINALS,
            "pterm:list",
            "the terminal",
            |list: &Vec<PlainTerminal>| !list.is_empty(),
        )
        .await;
    let terminal = PanelShows::Terminal {
        id: opened.id,
        started_at_ms: terminals[0].started_at_ms.expect("it says when it started"),
    };
    add(&mut one, &lead, terminal).await;
    hears(&mut two, &lead, "the terminal", |panels| panels.len() == 2).await;
    one.request::<PtermClose>(&PtermCloseRequest { id: opened.id })
        .await
        .unwrap();
    hears(&mut two, &lead, "it to be gone", |panels| panels.len() == 1).await;

    // A session in two groups, one of which goes.
    let mut groups = Vec::new();
    for name in ["Release", "Phone"] {
        let made = one
            .request::<GroupsAdd>(&GroupAddRequest {
                name: name.to_owned(),
                sessions: vec![thread.clone()],
            })
            .await
            .expect("the group is made");
        groups.push(made);
    }
    let heard: KeptGroups = two
        .event_on(GROUPS, "both groups", |list: &KeptGroups| {
            list.groups.len() == 2
        })
        .await;
    assert_eq!(heard.groups, groups);
    two.request::<GroupsRemove>(&GroupRequest {
        group: groups[0].id.clone(),
    })
    .await
    .unwrap();
    let heard: KeptGroups = one
        .event_on(GROUPS, "one group", |list: &KeptGroups| {
            list.groups.len() == 1 && list.groups[0].name == "Phone"
        })
        .await;
    assert_eq!(heard.groups[0].id, groups[1].id);
    let running = one.request::<SessionList>(&()).await.unwrap();
    assert_eq!(running.len(), 1, "the session runs on: {running:?}");

    // The next host brings the session back in a row of its own.
    drop((starter, one, two));
    host.stop(HostStopReason::Update).await;
    let host = RunningHost::start(config(&dirs, &endpoint, &agent));
    let mut client = TestClient::connect(&endpoint, &["terminal"]).await;
    let restored = client
        .request::<SessionRestore>(&RestoreSessionsRequest {
            sessions: vec![SessionToRestore {
                id: session.id,
                cols: 80,
                rows: 24,
                without_agent: false,
                without_profile: false,
            }],
        })
        .await
        .unwrap();
    assert!(restored.failed.is_empty(), "{:?}", restored.failed);
    let back = &restored.restored[0].launched.session;
    assert_ne!(back.id, session.id);
    assert_eq!(back.thread.as_deref(), Some(thread.as_str()));
    let list: KeptPanels = client
        .state_on(PANELS, "panels:list", "the session", |list: &KeptPanels| {
            of(list, &lead).is_some()
        })
        .await;
    let panels = of(&list, &lead).unwrap();
    assert_eq!((panels.len(), &panels[0].shows), (1, &notes));
    assert!(panels[0].kept);
    let phone = PanelOwner::Group {
        group: groups[1].id.clone(),
    };
    let member = &of(&list, &phone).expect("the group is there")[0];
    assert_eq!(member.session.as_ref().unwrap().id, back.id);

    client
        .request::<PanelsRemove>(&PanelRequest { panel: file.id })
        .await
        .unwrap();
    hears(&mut client, &lead, "it to be gone", <[_]>::is_empty).await;
    host.stop(HostStopReason::Stop).await;
}
