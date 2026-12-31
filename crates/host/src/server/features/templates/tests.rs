//! `template:*` and `workspace:create` as a client's requests reach them:
//! through the router of a host's features, over a store and a config
//! folder of their own, with Claude Code (the fake claude) as the agent whose
//! config a template imports from. No agent is ever run.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use floti_protocol::channel::{RequestChannel, Router, from_payload, to_payload};
use floti_protocol::channels::workspace::{
    AppMode, CreateTemplate, CreateTemplateRequest, CreateWorkspace, CreateWorkspaceOutcome,
    CreateWorkspaceRequest, DeleteTemplate, HostSettings, HostSettingsPatch, ImportIntoTemplate,
    ImportIntoTemplateRequest, ListTemplates, ReadTemplateDetail, RenameTemplate,
    RenameTemplateRequest, TemplateDeleteResult, TemplateDetail, TemplateImportResult,
    TemplateListing, TemplateMetadataRequest, TemplateRef, TemplateWriteResult, WorkspaceMode,
    WriteSettings, WriteTemplateMetadata,
};
use floti_protocol::message::Request;
use floti_protocol::{CapabilitySet, Message};
use tokio::sync::broadcast;

use super::super::blocking::answered;
use super::super::{Caller, Features};
use crate::agent::AgentBackend;
use crate::agent::antigravity::{AntigravityBackend, AntigravitySettings};
use crate::agent::claude_code::{ClaudeCodeBackend, ClaudeCodeSettings};
use crate::agent::codex::{CodexBackend, CodexSettings};
use crate::platform::process_tree;
use crate::server::events::Publication;
use crate::server::hosted::Hosted;
use crate::server::{CATALOGUE, HostRun};
use crate::session::ClientId;
use crate::store::Store;
use crate::testkit::{FakeAgent, TestDirs, link_folder};
use crate::workspace::templates::seed::SHIPPED_TEMPLATES;

/// A host's features over a store of their own, with the shell-like fake
/// agent first, then Claude Code, Codex and Antigravity.
struct World {
    features: Features,
    /// Last: fields drop in order, and the folder goes only once nothing in it is open.
    dirs: TestDirs,
}

impl World {
    fn new() -> Self {
        Self::after(|_| {})
    }

    /// A host started once `prepare` has had the folders.
    fn after(prepare: impl FnOnce(&TestDirs)) -> Self {
        Self::made(prepare, false)
    }

    /// A host told its config folder is another host's to write.
    fn read_only() -> Self {
        Self::made(|_| {}, true)
    }

    fn made(prepare: impl FnOnce(&TestDirs), config_read_only: bool) -> Self {
        let dirs = TestDirs::new();
        prepare(&dirs);
        let claude = Arc::new(ClaudeCodeBackend::new(
            ClaudeCodeSettings {
                program: crate::testkit::node().into(),
                leading_args: Vec::new(),
                config_dir: dirs.home.join(".claude"),
                pass_config_dir: true,
                sign_in_var: None,
                search_first: Vec::new(),
            },
            Arc::new(process_tree::Native),
        ));
        let codex = Arc::new(CodexBackend::new(CodexSettings {
            program: "floti-no-such-codex".into(),
            config_dir: codex_home(&dirs),
            pass_config_dir: true,
            search_first: Vec::new(),
            path: None,
            ask_within: crate::agent::ask::ASK_WITHIN,
        }));
        let agy = Arc::new(AntigravityBackend::new(AntigravitySettings {
            program: "floti-no-such-agy".into(),
            leading_args: Vec::new(),
            home: dirs.home.clone(),
            state_dir: agy_state(&dirs),
            pass_state_dir: true,
            search_after: Vec::new(),
            path: None,
            ask_within: crate::agent::ask::ASK_WITHIN,
        }));
        let backends: Vec<Arc<dyn AgentBackend>> = vec![
            Arc::new(FakeAgent::new("fake agent", &dirs).backend(Vec::<String>::new())),
            claude,
            codex,
            agy,
        ];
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
                config_read_only,
                updates: None,
                tailscale: Default::default(),
                speech: Default::default(),
                speech_cleanup: Default::default(),
                local_models: Default::default(),
            },
        )
        .unwrap();
        Self { features, dirs }
    }

    fn ask<C: RequestChannel>(&self, request: &C::Request) -> Result<C::Response, String> {
        let mut router = Router::new(&CATALOGUE, CapabilitySet::default());
        self.features
            .requests(Caller::new(ClientId(1)), &mut router);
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

    fn templates(&self) -> PathBuf {
        templates_of(&self.dirs)
    }

    fn listed(&self) -> Vec<(String, String, Option<String>)> {
        let listing: TemplateListing = self.ask::<ListTemplates>(&()).unwrap();
        listing
            .templates
            .into_iter()
            .filter(|choice| !choice.built_in)
            .map(|choice| (choice.id, choice.label, choice.description))
            .collect()
    }

    fn set_roots(&self, roots: &[&Path]) {
        let _: HostSettings = self
            .ask::<WriteSettings>(&HostSettingsPatch {
                scan_roots: Some(roots.iter().map(|root| text(root)).collect()),
                ..HostSettingsPatch::default()
            })
            .unwrap();
    }

    fn create_workspace(&self, dir: &Path, name: &str) -> CreateWorkspaceOutcome {
        self.ask::<CreateWorkspace>(&CreateWorkspaceRequest {
            mode: WorkspaceMode::New,
            dir: text(dir),
            name: Some(name.into()),
            template: None,
        })
        .unwrap()
    }
}

/// Antigravity's state root under the test's home.
fn agy_state(dirs: &TestDirs) -> PathBuf {
    dirs.home.join(".gemini").join("antigravity-cli")
}

/// Codex's config folder, `CODEX_HOME`, under the test's home.
fn codex_home(dirs: &TestDirs) -> PathBuf {
    dirs.home.join(".codex")
}

fn put(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn templates_of(dirs: &TestDirs) -> PathBuf {
    dirs.config.join("templates")
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

/// The scan roots in every `settings:changed` since the last call.
fn roots_heard(listener: &mut broadcast::Receiver<Publication>) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    while let Ok(publication) = listener.try_recv() {
        if publication.channel == "settings:changed" {
            out.push(
                from_payload::<HostSettings>(&publication.payload)
                    .unwrap()
                    .scan_roots,
            );
        }
    }
    out
}

#[tokio::test]
async fn a_host_seeds_only_the_shipped_readme_into_a_templates_folder_that_is_absent() {
    let world = World::new();
    let dir = world.templates();
    for (relative, content) in SHIPPED_TEMPLATES {
        let file = relative
            .split('/')
            .fold(dir.clone(), |at, part| at.join(part));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            *content,
            "{relative}"
        );
    }
    let listing: TemplateListing = world.ask::<ListTemplates>(&()).unwrap();
    let ids: Vec<&str> = listing
        .templates
        .iter()
        .map(|choice| choice.id.as_str())
        .collect();
    assert_eq!(ids, ["starter"]);
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        1,
        "the README and nothing else"
    );
    assert_eq!(listing.dir, text(&dir));
    assert!(listing.problems.is_empty(), "{:?}", listing.problems);
}

#[tokio::test]
async fn a_host_whose_config_folder_is_another_hosts_seeds_no_templates_and_still_lists_the_scaffold()
 {
    let world = World::read_only();
    assert!(!world.templates().exists(), "nothing was written");
    let listing: TemplateListing = world.ask::<ListTemplates>(&()).unwrap();
    let ids: Vec<&str> = listing
        .templates
        .iter()
        .map(|choice| choice.id.as_str())
        .collect();
    assert_eq!(ids, ["starter"]);
}

#[tokio::test]
async fn a_host_writes_nothing_into_a_templates_folder_that_is_there_however_it_was_left() {
    // Empty, edited, and with the README deleted: the folder being there is
    // the whole test, so none of them is written to.
    let empty = World::after(|dirs| std::fs::create_dir_all(templates_of(dirs)).unwrap());
    assert_eq!(std::fs::read_dir(empty.templates()).unwrap().count(), 0);

    let edited = World::after(|dirs| {
        let dir = templates_of(dirs);
        std::fs::create_dir_all(dir.join("example")).unwrap();
        std::fs::write(dir.join("README.md"), "mine now").unwrap();
        std::fs::write(
            dir.join("example").join("template.yaml"),
            "label: \"Mine\"\n",
        )
        .unwrap();
    });
    let dir = edited.templates();
    assert_eq!(
        std::fs::read_to_string(dir.join("README.md")).unwrap(),
        "mine now"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("example").join("template.yaml")).unwrap(),
        "label: \"Mine\"\n"
    );
    assert!(!dir.join("example").join("CLAUDE.md.tpl").exists());

    let trimmed = World::after(|dirs| {
        let dir = templates_of(dirs);
        std::fs::create_dir_all(dir.join("example")).unwrap();
        std::fs::write(dir.join("example").join("CLAUDE.md.tpl"), "# {{NAME}}\n").unwrap();
    });
    assert!(!trimmed.templates().join("README.md").exists());
}

#[tokio::test]
async fn creates_describes_renames_and_deletes_a_template_in_the_folder_the_picker_reads() {
    let world = World::new();
    let created: TemplateWriteResult = world
        .ask::<CreateTemplate>(&CreateTemplateRequest {
            name: "draft".into(),
            label: None,
            description: None,
        })
        .unwrap();
    assert_eq!(
        created,
        TemplateWriteResult {
            ok: true,
            template: Some("draft".into()),
            problems: Vec::new()
        }
    );
    let files: Vec<String> = std::fs::read_dir(world.templates().join("draft"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(files, ["template.yaml"]);

    let described: TemplateWriteResult = world
        .ask::<WriteTemplateMetadata>(&TemplateMetadataRequest {
            template: "draft".into(),
            label: "Draft kit".into(),
            description: "For drafts.".into(),
        })
        .unwrap();
    assert!(described.ok, "{:?}", described.problems);
    let wanted = |id: &str| {
        (
            id.to_owned(),
            "Draft kit".to_owned(),
            Some("For drafts.".to_owned()),
        )
    };
    assert!(world.listed().contains(&wanted("draft")));

    let renamed: TemplateWriteResult = world
        .ask::<RenameTemplate>(&RenameTemplateRequest {
            template: "draft".into(),
            name: "final".into(),
        })
        .unwrap();
    assert_eq!(
        renamed,
        TemplateWriteResult {
            ok: true,
            template: Some("final".into()),
            problems: Vec::new()
        }
    );
    let after_rename = world.listed();
    assert!(after_rename.contains(&wanted("final")));
    assert!(!after_rename.iter().any(|(id, _, _)| id == "draft"));

    let detail: TemplateDetail = world
        .ask::<ReadTemplateDetail>(&TemplateRef {
            template: "final".into(),
        })
        .unwrap();
    assert_eq!(detail.label, "Draft kit");
    assert!(detail.has_manifest);

    let deleted: TemplateDeleteResult = world
        .ask::<DeleteTemplate>(&TemplateRef {
            template: "final".into(),
        })
        .unwrap();
    assert!(deleted.ok, "{:?}", deleted.problems);
    assert!(!world.templates().join("final").exists());
    assert!(!world.listed().iter().any(|(id, _, _)| id == "final"));
}

#[tokio::test]
async fn a_template_delete_unlinks_a_link_and_what_it_points_at_survives() {
    let world = World::new();
    let canary = world.dirs.folder("canary");
    std::fs::write(canary.join("do-not-touch.txt"), "untouched").unwrap();
    let _: TemplateWriteResult = world
        .ask::<CreateTemplate>(&CreateTemplateRequest {
            name: "hostile".into(),
            label: None,
            description: None,
        })
        .unwrap();
    link_folder(&canary, &world.templates().join("hostile").join("escape"));

    let deleted: TemplateDeleteResult = world
        .ask::<DeleteTemplate>(&TemplateRef {
            template: "hostile".into(),
        })
        .unwrap();

    assert!(deleted.ok, "{:?}", deleted.problems);
    assert!(!world.templates().join("hostile").exists());
    assert_eq!(
        std::fs::read_to_string(canary.join("do-not-touch.txt")).unwrap(),
        "untouched"
    );
}

#[tokio::test]
async fn offers_the_user_scope_to_copy_from_and_copies_a_skill_as_its_whole_folder() {
    let world = World::after(|dirs| {
        // A skill of the user's own, with a file bundled beside its SKILL.md.
        let skill = dirs.home.join(".claude").join("skills").join("think");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nname: think\ndescription: Think it through.\n---\nUse {{NAME}} as written.\n",
        )
        .unwrap();
        std::fs::write(skill.join("reference.md"), "# reference\n").unwrap();
    });
    let claude = world.dirs.home.join(".claude");
    let skill = claude.join("skills").join("think");
    let _: TemplateWriteResult = world
        .ask::<CreateTemplate>(&CreateTemplateRequest {
            name: "kit".into(),
            label: None,
            description: None,
        })
        .unwrap();

    let result: TemplateImportResult = world
        .ask::<ImportIntoTemplate>(&ImportIntoTemplateRequest {
            template: "kit".into(),
            scope_path: text(&claude),
            paths: vec![text(&skill.join("SKILL.md"))],
        })
        .unwrap();

    assert!(result.problems.is_empty(), "{:?}", result.problems);
    let mut created = result.created.clone();
    created.sort();
    assert_eq!(
        created,
        [
            ".claude/skills/think/SKILL.md",
            ".claude/skills/think/reference.md"
        ]
    );
    let copied = world
        .templates()
        .join("kit")
        .join(".claude")
        .join("skills")
        .join("think");
    assert_eq!(
        std::fs::read(copied.join("SKILL.md")).unwrap(),
        std::fs::read(skill.join("SKILL.md")).unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(copied.join("reference.md")).unwrap(),
        "# reference\n"
    );
}

#[tokio::test]
async fn copies_a_shared_shape_scopes_agents_md_and_a_skill_where_the_shared_shape_keeps_them() {
    let world = World::new();
    let hub = world.dirs.folder("hub");
    let skill = hub.join(".agents").join("skills").join("plan");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::write(hub.join("AGENTS.md"), "# hub\n").unwrap();
    std::fs::write(skill.join("SKILL.md"), "---\nname: plan\n---\n").unwrap();
    std::fs::write(skill.join("reference.md"), "# reference\n").unwrap();
    let _: TemplateWriteResult = world
        .ask::<CreateTemplate>(&CreateTemplateRequest {
            name: "kit".into(),
            label: None,
            description: None,
        })
        .unwrap();

    let result: TemplateImportResult = world
        .ask::<ImportIntoTemplate>(&ImportIntoTemplateRequest {
            template: "kit".into(),
            scope_path: text(&hub),
            paths: vec![text(&hub.join("AGENTS.md")), text(&skill.join("SKILL.md"))],
        })
        .unwrap();

    assert!(result.problems.is_empty(), "{:?}", result.problems);
    let mut created = result.created.clone();
    created.sort();
    assert_eq!(
        created,
        [
            ".agents/skills/plan/SKILL.md",
            ".agents/skills/plan/reference.md",
            "AGENTS.md"
        ]
    );
    let kit = world.templates().join("kit");
    assert_eq!(
        std::fs::read_to_string(kit.join("AGENTS.md")).unwrap(),
        "# hub\n"
    );
    assert!(kit.join(".agents/skills/plan/reference.md").is_file());
}

#[tokio::test]
async fn an_import_of_a_file_the_scope_no_longer_lists_says_so_and_copies_nothing() {
    let world = World::new();
    let claude = world.dirs.home.join(".claude");
    let _: TemplateWriteResult = world
        .ask::<CreateTemplate>(&CreateTemplateRequest {
            name: "kit".into(),
            label: None,
            description: None,
        })
        .unwrap();

    let gone = claude.join("skills").join("gone").join("SKILL.md");
    let result: TemplateImportResult = world
        .ask::<ImportIntoTemplate>(&ImportIntoTemplateRequest {
            template: "kit".into(),
            scope_path: text(&claude),
            paths: vec![text(&gone)],
        })
        .unwrap();

    assert!(!result.ok);
    assert!(result.created.is_empty());
    assert_eq!(
        result.problems,
        [format!(
            "{} is no longer in User. Choose the source again.",
            text(&gone)
        )]
    );
}

#[tokio::test]
async fn copies_from_codexs_own_folder_into_where_a_project_keeps_each_file_for_codex() {
    let world = World::after(|dirs| {
        let home = codex_home(dirs);
        put(&home.join("AGENTS.md"), "# mine\n");
        put(&home.join("config.toml"), "model = \"m\"\n");
        put(
            &home.join("skills/review/SKILL.md"),
            "---\nname: review\n---\n",
        );
        put(&home.join("skills/review/checklist.md"), "- one\n");
        put(
            &home.join("agents/reviewer.toml"),
            "description = \"Reviews.\"\n",
        );
        put(&home.join("auth.json"), "{\"secret\":true}");
    });
    let home = codex_home(&world.dirs);
    let _: TemplateWriteResult = world
        .ask::<CreateTemplate>(&CreateTemplateRequest {
            name: "kit".into(),
            label: None,
            description: None,
        })
        .unwrap();

    let result: TemplateImportResult = world
        .ask::<ImportIntoTemplate>(&ImportIntoTemplateRequest {
            template: "kit".into(),
            scope_path: text(&home),
            paths: [
                "AGENTS.md",
                "config.toml",
                "skills/review/SKILL.md",
                "agents/reviewer.toml",
            ]
            .iter()
            .map(|rel| text(&home.join(rel)))
            .collect(),
        })
        .unwrap();

    // The user's own config.toml can hold secrets, so it is never copied.
    assert_eq!(result.problems.len(), 1, "{:?}", result.problems);
    assert!(
        result.problems[0].starts_with("config.toml was left out")
            && result.problems[0].contains("secrets"),
        "{:?}",
        result.problems
    );
    let mut created = result.created.clone();
    created.sort();
    assert_eq!(
        created,
        [
            ".agents/skills/review/SKILL.md",
            ".agents/skills/review/checklist.md",
            ".codex/agents/reviewer.toml",
            "AGENTS.md"
        ]
    );
    let kit = world.templates().join("kit");
    assert!(!kit.join(".codex/config.toml").exists());
    assert!(!kit.join("auth.json").exists());
}

#[tokio::test]
async fn no_secret_of_codexs_own_config_reaches_a_template() {
    const TOKEN: &str = "sk-fixture-token-never-copied";
    let world = World::after(|dirs| {
        let home = codex_home(dirs);
        put(&home.join("AGENTS.md"), "# mine\n");
        put(
            &home.join("config.toml"),
            &format!(
                "model = \"m\"\n[mcp_servers.docs]\nurl = \"https://docs.example.com/mcp\"\n\
                 bearer_token = \"{TOKEN}\"\n[mcp_servers.docs.env]\nDOCS_TOKEN = \"{TOKEN}\"\n"
            ),
        );
        put(
            &home.join("skills/review/SKILL.md"),
            "---\nname: review\n---\n",
        );
        put(
            &home.join("agents/reviewer.toml"),
            "description = \"Reviews.\"\n",
        );
    });
    let home = codex_home(&world.dirs);
    let _: TemplateWriteResult = world
        .ask::<CreateTemplate>(&CreateTemplateRequest {
            name: "kit".into(),
            label: None,
            description: None,
        })
        .unwrap();

    // Everything the user could tick in Codex's folder.
    let _: TemplateImportResult = world
        .ask::<ImportIntoTemplate>(&ImportIntoTemplateRequest {
            template: "kit".into(),
            scope_path: text(&home),
            paths: [
                "AGENTS.md",
                "config.toml",
                "skills/review/SKILL.md",
                "agents/reviewer.toml",
            ]
            .iter()
            .map(|rel| text(&home.join(rel)))
            .collect(),
        })
        .unwrap();

    let mut pending = vec![world.templates().join("kit")];
    let mut read = 0;
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() {
                let bytes = std::fs::read(entry.path()).unwrap();
                assert!(
                    !String::from_utf8_lossy(&bytes).contains(TOKEN),
                    "{} holds the token",
                    entry.path().display()
                );
                read += 1;
            }
        }
    }
    assert!(read >= 3, "the import copied the other files ({read} read)");
}

#[tokio::test]
async fn copies_a_projects_codex_folder_where_it_is_beside_claude_codes() {
    let world = World::new();
    let project = world.dirs.folder("project");
    put(&project.join(".codex/config.toml"), "model = \"m\"\n");
    put(&project.join(".codex/agents/helper.toml"), "\n");
    put(&project.join(".claude/settings.json"), "{}\n");
    let _: TemplateWriteResult = world
        .ask::<CreateTemplate>(&CreateTemplateRequest {
            name: "kit".into(),
            label: None,
            description: None,
        })
        .unwrap();

    let result: TemplateImportResult = world
        .ask::<ImportIntoTemplate>(&ImportIntoTemplateRequest {
            template: "kit".into(),
            scope_path: text(&project),
            paths: [
                ".codex/config.toml",
                ".codex/agents/helper.toml",
                ".claude/settings.json",
            ]
            .iter()
            .map(|rel| text(&project.join(rel)))
            .collect(),
        })
        .unwrap();

    assert!(result.problems.is_empty(), "{:?}", result.problems);
    let mut created = result.created.clone();
    created.sort();
    assert_eq!(
        created,
        [
            ".claude/settings.json",
            ".codex/agents/helper.toml",
            ".codex/config.toml"
        ]
    );
}

#[tokio::test]
async fn a_projects_antigravity_files_are_copied_where_they_are_but_its_mcp_config_is_left_out() {
    let world = World::new();
    let project = world.dirs.folder("project");
    put(&project.join("GEMINI.md"), "# gemini\n");
    put(&project.join(".agents/rules/style.md"), "Be brief.\n");
    put(
        &project.join("_agents/skills/ship/SKILL.md"),
        "---\nname: ship\n---\n",
    );
    put(
        &project.join(".agents/mcp_config.json"),
        r#"{ "mcpServers": { "docs": { "url": "http://127.0.0.1:9/mcp", "headers": { "Authorization": "Bearer made-up-token-3e9a" } } } }"#,
    );
    let _: TemplateWriteResult = world
        .ask::<CreateTemplate>(&CreateTemplateRequest {
            name: "kit".into(),
            label: None,
            description: None,
        })
        .unwrap();

    let result: TemplateImportResult = world
        .ask::<ImportIntoTemplate>(&ImportIntoTemplateRequest {
            template: "kit".into(),
            scope_path: text(&project),
            paths: [
                "GEMINI.md",
                ".agents/rules/style.md",
                "_agents/skills/ship/SKILL.md",
                ".agents/mcp_config.json",
            ]
            .iter()
            .map(|rel| text(&project.join(rel)))
            .collect(),
        })
        .unwrap();

    let mut created = result.created.clone();
    created.sort();
    assert_eq!(
        created,
        [
            ".agents/rules/style.md",
            "GEMINI.md",
            "_agents/skills/ship/SKILL.md"
        ]
    );
    assert_eq!(result.problems.len(), 1, "{:?}", result.problems);
    assert!(result.problems[0].starts_with("mcp_config.json was left out"));
    assert!(
        !world
            .templates()
            .join("kit/.agents/mcp_config.json")
            .exists()
    );
}

#[tokio::test]
async fn antigravitys_own_settings_never_reach_a_template_and_its_credential_is_never_listed() {
    let world = World::after(|dirs| {
        put(
            &agy_state(dirs).join("settings.json"),
            r#"{ "sandboxProxy": { "token": "made-up-token-3e9a" } }"#,
        );
        put(&agy_state(dirs).join("keybindings.json"), "[]");
        put(
            &agy_state(dirs).join("antigravity-oauth-token"),
            "made-up-token-3e9a",
        );
    });
    let state = agy_state(&world.dirs);
    let _: TemplateWriteResult = world
        .ask::<CreateTemplate>(&CreateTemplateRequest {
            name: "kit".into(),
            label: None,
            description: None,
        })
        .unwrap();
    let result: TemplateImportResult = world
        .ask::<ImportIntoTemplate>(&ImportIntoTemplateRequest {
            template: "kit".into(),
            scope_path: text(&state),
            paths: [
                "settings.json",
                "keybindings.json",
                "antigravity-oauth-token",
            ]
            .iter()
            .map(|rel| text(&state.join(rel)))
            .collect(),
        })
        .unwrap();
    assert!(result.created.is_empty(), "{:?}", result.created);
    let problems = result.problems.join("\n");
    assert!(
        problems.contains("settings.json was left out"),
        "{problems}"
    );
    assert!(
        problems.contains("antigravity-oauth-token is no longer in"),
        "never listed, so it cannot be named: {problems}"
    );
    let mut pending = vec![world.templates()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            if entry.file_type().unwrap().is_dir() {
                pending.push(entry.path());
            } else {
                let bytes = std::fs::read(entry.path()).unwrap_or_default();
                assert!(
                    !String::from_utf8_lossy(&bytes).contains("made-up-token-3e9a"),
                    "{}",
                    entry.path().display()
                );
            }
        }
    }
}

#[tokio::test]
async fn a_credential_named_in_an_import_is_skipped_and_never_copied() {
    let world = World::after(|dirs| {
        put(
            &dirs.home.join(".claude/.credentials.json"),
            "{\"secret\":true}",
        );
        put(&codex_home(dirs).join("auth.json"), "{\"secret\":true}");
    });
    let claude = world.dirs.home.join(".claude");
    let home = codex_home(&world.dirs);
    let _: TemplateWriteResult = world
        .ask::<CreateTemplate>(&CreateTemplateRequest {
            name: "kit".into(),
            label: None,
            description: None,
        })
        .unwrap();

    // Claude Code's tree names its credential file, so a request can name it.
    let claude_result: TemplateImportResult = world
        .ask::<ImportIntoTemplate>(&ImportIntoTemplateRequest {
            template: "kit".into(),
            scope_path: text(&claude),
            paths: vec![text(&claude.join(".credentials.json"))],
        })
        .unwrap();
    assert!(!claude_result.ok);
    assert_eq!(
        claude_result.problems,
        [".credentials.json was skipped, because it holds a credential."]
    );
    // Codex's does not list one at all.
    let codex_result: TemplateImportResult = world
        .ask::<ImportIntoTemplate>(&ImportIntoTemplateRequest {
            template: "kit".into(),
            scope_path: text(&home),
            paths: vec![text(&home.join("auth.json"))],
        })
        .unwrap();
    assert!(!codex_result.ok);
    assert!(codex_result.created.is_empty());

    let kit = world.templates().join("kit");
    assert!(!kit.join(".claude/.credentials.json").exists());
    assert!(!kit.join(".codex/auth.json").exists());
}

#[tokio::test]
async fn a_new_workspace_joins_the_scan_roots_and_every_settings_subscriber_hears_it() {
    let world = World::new();
    let elsewhere = world.dirs.folder("projects");
    world.set_roots(&[&elsewhere]);
    let parent = world.dirs.folder("workspaces");
    let mut listener = world.features.events().listen(ClientId(2));

    let outcome = world.create_workspace(&parent, "work");

    let workspace = text(&parent.join("work"));
    assert_eq!(outcome.path.as_deref(), Some(workspace.as_str()));
    assert!(outcome.problems.is_empty(), "{:?}", outcome.problems);
    assert_eq!(outcome.roots, [text(&elsewhere), workspace.clone()]);
    assert_eq!(
        roots_heard(&mut listener),
        [vec![text(&elsewhere), workspace]]
    );
}

#[tokio::test]
async fn a_new_workspace_under_a_scan_root_is_not_added_a_second_time() {
    let world = World::new();
    let parent = world.dirs.folder("workspaces");
    world.set_roots(&[&parent]);
    let mut listener = world.features.events().listen(ClientId(2));

    let outcome = world.create_workspace(&parent, "work");

    assert!(outcome.path.is_some(), "{:?}", outcome.problems);
    assert_eq!(outcome.roots, [text(&parent)]);
    assert!(roots_heard(&mut listener).is_empty());
}

#[tokio::test]
async fn a_refused_workspace_changes_no_roots_and_answers_the_roots_as_they_are() {
    let world = World::new();
    let parent = world.dirs.folder("workspaces");
    std::fs::create_dir(parent.join("work")).unwrap();
    let elsewhere = world.dirs.folder("projects");
    world.set_roots(&[&elsewhere]);
    let mut listener = world.features.events().listen(ClientId(2));

    let outcome = world.create_workspace(&parent, "work");

    assert_eq!(outcome.path, None);
    assert_eq!(
        outcome.problems,
        [format!("{} already exists.", text(&parent.join("work")))]
    );
    assert_eq!(outcome.roots, [text(&elsewhere)]);
    assert!(roots_heard(&mut listener).is_empty());
}

#[tokio::test]
async fn a_workspace_made_with_no_template_named_is_starter() {
    let world = World::new();
    let parent = world.dirs.folder("workspaces");

    let outcome = world.create_workspace(&parent, "my work");

    assert!(outcome.problems.is_empty(), "{:?}", outcome.problems);
    let workspace = parent.join("my work");
    let mut entries: Vec<String> = std::fs::read_dir(&workspace)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    entries.sort();
    assert_eq!(entries, ["AGENTS.md", "repos", "workspace.yaml"]);
    assert_eq!(
        std::fs::read_dir(workspace.join("repos")).unwrap().count(),
        0
    );
    let agents_md = std::fs::read_to_string(workspace.join("AGENTS.md")).unwrap();
    assert!(agents_md.starts_with("# my work\n"), "{agents_md}");
}

#[tokio::test]
async fn a_workspace_made_from_a_template_in_the_hosts_folder_carries_its_tree() {
    let world = World::new();
    let parent = world.dirs.folder("workspaces");
    let template = world.templates().join("client-work");
    std::fs::create_dir_all(template.join("dot-claude").join("skills")).unwrap();
    std::fs::write(
        template.join("dot-claude").join("skills").join(".gitkeep"),
        "",
    )
    .unwrap();
    std::fs::write(template.join("CLAUDE.md.tpl"), "# {{NAME}}\n").unwrap();

    let outcome: CreateWorkspaceOutcome = world
        .ask::<CreateWorkspace>(&CreateWorkspaceRequest {
            mode: WorkspaceMode::New,
            dir: text(&parent),
            name: Some("work".into()),
            template: Some("client-work".into()),
        })
        .unwrap();

    assert!(outcome.problems.is_empty(), "{:?}", outcome.problems);
    let claude_md = std::fs::read_to_string(parent.join("work").join("CLAUDE.md")).unwrap();
    assert!(claude_md.starts_with("# work\n"), "{claude_md}");
    assert!(parent.join("work").join(".claude").join("skills").is_dir());
}

#[tokio::test]
async fn an_agents_workspace_is_a_new_folder_floti_scans_where_the_agent_may_write() {
    let world = World::new();
    let work = world.dirs.folder("my work");
    let outside = world.dirs.folder("elsewhere");
    world.set_roots(&[&work]);
    let workspaces = world.features.workspaces();

    assert!(workspaces.make(&work.join("new"), None, |_| false).is_err());
    assert!(!work.join("new").exists() && !outside.join("new").exists());

    let made = workspaces
        .make(&work.join("new"), None, |path| {
            path.starts_with(work.join("new"))
        })
        .unwrap();
    assert_eq!(made.path, Some(text(&work.join("new"))));
    assert!(made.problems.is_empty(), "{:?}", made.problems);
    assert_eq!(made.roots, [text(&work)], "what is scanned stays");
    // One that is there is the user's to change.
    let again = workspaces.make(&work.join("new"), None, |_| true).unwrap();
    assert_eq!(again.path, None, "{again:?}");

    // One elsewhere is itself scanned from then on.
    let made = workspaces
        .make(&outside.join("new"), None, |_| true)
        .unwrap();
    assert_eq!(made.roots, [text(&work), text(&outside.join("new"))]);
}
