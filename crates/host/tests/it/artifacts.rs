//! Artifacts through a running host: a client lists what earlier hosts kept,
//! fetches a version's files in pieces and hears of what changes.

use std::sync::{Arc, Mutex};

use floti_host::agent::AgentBackend;
use floti_host::fake_agent;
use floti_host::server::{ArtifactBook, HostConfig, HostRun, Maker, Publish, Reach};
use floti_host::store::Store;
use floti_host::testkit::{FakeAgent, RunningHost, TestClient, TestDirs};
use floti_host::workspace::reading::Readable;
use floti_host::workspace::roots::KnownRoots;
use floti_protocol::channels::artifacts::{
    ARTIFACT_FILE_PIECE_LEN, ArtifactDeleteRequest, ArtifactFileRequest, ArtifactPictureRequest,
    ArtifactVersionRequest, ArtifactVersionsRequest, ArtifactsDelete, ArtifactsFile,
    ArtifactsFiles, ArtifactsPicture, ArtifactsVersions, KeptArtifacts,
};
use floti_protocol::channels::host::HostStopReason;
use floti_protocol::{BackendId, Bytes};

const LIST: u64 = 30;

fn config(dirs: &TestDirs, agent: &FakeAgent) -> HostConfig {
    HostConfig {
        run: HostRun::default(),
        folders: dirs.folders(),
        endpoint: dirs.endpoint(),
        backends: vec![Arc::new(agent.backend(Vec::<&str>::new())) as Arc<dyn AgentBackend>],
        inherited_env: std::env::vars_os().collect(),
    }
}

/// Two versions of a page with a file of `bytes`, kept as a host keeps them.
pub(crate) fn kept_before(dirs: &TestDirs, bytes: &[u8]) -> String {
    let folder = dirs.folder("a project");
    let page = folder.join("page.html");
    std::fs::write(&page, "<title>Page</title><img src='big.bin'>").unwrap();
    std::fs::write(folder.join("big.bin"), bytes).unwrap();
    let store = Arc::new(Mutex::new(Store::open(&dirs.data).unwrap()));
    let known = folder.display().to_string();
    let roots = KnownRoots::new(Arc::clone(&store), move || vec![known.clone()]);
    let book = ArtifactBook::open(
        &dirs.data,
        store,
        Reach::new(Arc::new(Readable::new(Arc::new(roots), Vec::new)), Vec::new),
    )
    .unwrap();
    let publish = |id: Option<&str>| {
        book.publish(
            &Publish {
                path: &page,
                title: None,
                summary: None,
                id,
                from: None,
                by: Maker {
                    session: Some(1),
                    title: None,
                    backend: BackendId::claude_code(),
                },
            },
            &|_, _| None,
        )
        .unwrap()
        .id
    };
    let id = publish(None);
    publish(Some(&id))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_lists_artifacts_fetches_their_files_in_pieces_and_hears_of_changes() {
    let dirs = TestDirs::new();
    let agent = fake_agent!(&dirs);
    let len = usize::try_from(ARTIFACT_FILE_PIECE_LEN).unwrap() + 17;
    let big: Vec<u8> = (0..len).map(|at| (at * 31 % 251) as u8).collect();
    let id = kept_before(&dirs, &big);

    let config = config(&dirs, &agent);
    let endpoint = config.endpoint.clone();
    let host = RunningHost::start(config);
    let mut client = TestClient::connect(&endpoint, &[]).await;
    let list: KeptArtifacts = client
        .state_on(
            LIST,
            "artifacts:list",
            "the artifact",
            |list: &KeptArtifacts| !list.artifacts.is_empty(),
        )
        .await;
    assert_eq!(list.artifacts.len(), 1);
    let listed = &list.artifacts[0];
    assert_eq!((listed.id.as_str(), listed.version), (id.as_str(), 2));
    assert_eq!((listed.title.as_str(), listed.picture), ("Page", false));

    let versions = client
        .request::<ArtifactsVersions>(&ArtifactVersionsRequest {
            artifact: id.clone(),
        })
        .await
        .unwrap();
    assert_eq!(versions.versions.len(), 2);
    let files = client
        .request::<ArtifactsFiles>(&ArtifactVersionRequest {
            artifact: id.clone(),
            version: 1,
        })
        .await
        .unwrap();
    assert_eq!(files.entry, "page.html");
    assert!(files.headers["Content-Security-Policy"].contains("connect-src 'none'"));
    assert_eq!(files.headers["Access-Control-Allow-Origin"], "*");
    assert_eq!(files.files.len(), 2);

    let mut arrived: Vec<u8> = Vec::new();
    let mut pieces = 0;
    while arrived.len() < len {
        let piece = client
            .request::<ArtifactsFile>(&ArtifactFileRequest {
                artifact: id.clone(),
                version: 1,
                path: "big.bin".to_owned(),
                offset: arrived.len() as u64,
            })
            .await
            .unwrap();
        assert_eq!((piece.status, piece.total_bytes), (200, len as u64));
        assert!(!piece.body.is_empty());
        arrived.extend_from_slice(piece.body.as_slice());
        pieces += 1;
    }
    assert_eq!(pieces, 2);
    assert!(arrived == big, "the pieces do not add up to the file");

    let mut picture = ArtifactPictureRequest {
        artifact: id.clone(),
        version: 2,
        draw: Some(Bytes(b"\x89PNG\r\n\x1a\npicture".to_vec())),
    };
    client.request::<ArtifactsPicture>(&picture).await.unwrap();
    client
        .event_on(LIST, "its picture", |list: &KeptArtifacts| {
            list.artifacts[0].picture
        })
        .await;
    let drawn = picture.draw.take();
    let kept = client.request::<ArtifactsPicture>(&picture).await.unwrap();
    assert_eq!(kept.picture.map(|kept| kept.body), drawn);

    client
        .request::<ArtifactsDelete>(&ArtifactDeleteRequest { artifact: id })
        .await
        .unwrap();
    client
        .event_on(LIST, "it to be gone", |list: &KeptArtifacts| {
            list.artifacts.is_empty()
        })
        .await;
    host.stop(HostStopReason::Stop).await;
}
