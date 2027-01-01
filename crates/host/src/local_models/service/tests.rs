use std::fs;

use floti_protocol::channels::local_models::{LocalModelFit, LocalModelSetOptionsRequest};
use floti_protocol::channels::workspace::{LOCAL_MODEL_CARD_AUTOMATIC, LOCAL_MODEL_CARD_NONE};

use super::*;
use crate::platform::graphics::{Card, Cuda, Maker};
use crate::testkit::{FakeModelServer, TestDirs, gguf_model};
use crate::workspace::settings::defaults;

const GB: u64 = 1 << 30;

fn card(name: &str, memory: Option<u64>) -> Card {
    Card {
        name: name.to_owned(),
        maker: Maker::Nvidia,
        memory,
        shares_memory: Some(false),
        free: None,
        cuda: Cuda::Runs {
            major: 13,
            minor: 0,
        },
        vulkan: Some(true),
        metal: Some(false),
    }
}

/// Graphics that work in the computer's memory.
fn sharing(name: &str, metal: bool) -> Card {
    Card {
        shares_memory: Some(true),
        metal: Some(metal),
        cuda: Cuda::No,
        ..card(name, Some(GB))
    }
}

fn hardware(cards: Option<Vec<Card>>, memory: Option<u64>) -> Hardware {
    Hardware {
        cards,
        memory,
        cores: None,
    }
}

struct World {
    models: LocalModels,
    settings: HostSettings,
    told: Arc<Mutex<Vec<LocalModelsState>>>,
    folder: PathBuf,
    dirs: TestDirs,
    runtime: tokio::runtime::Runtime,
}

impl World {
    /// A computer with a card of 12 GB and 32 GB of memory, whose user added
    /// a folder.
    fn new() -> Self {
        Self::with_servers(Vec::new())
    }

    /// With these ports to look for the user's model servers at.
    fn with_servers(usual: Vec<Usual>) -> Self {
        let dirs = TestDirs::new();
        let folder = dirs.folder("my models");
        let settings = HostSettings {
            local_model_folders: vec![folder.to_string_lossy().into_owned()],
            ..defaults()
        };
        let told = Arc::new(Mutex::new(Vec::new()));
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let models = Self::models(&runtime, &dirs, &settings, &told, usual);
        Self {
            models,
            settings,
            told,
            folder,
            dirs,
            runtime,
        }
    }

    fn models(
        runtime: &tokio::runtime::Runtime,
        dirs: &TestDirs,
        settings: &HostSettings,
        told: &Arc<Mutex<Vec<LocalModelsState>>>,
        servers: Vec<Usual>,
    ) -> LocalModels {
        Self::models_in(UserEnv::default(), runtime, dirs, settings, told, servers)
    }

    /// With these variables in the host's environment.
    fn models_in(
        env: UserEnv,
        runtime: &tokio::runtime::Runtime,
        dirs: &TestDirs,
        settings: &HostSettings,
        told: &Arc<Mutex<Vec<LocalModelsState>>>,
        servers: Vec<Usual>,
    ) -> LocalModels {
        let cards = vec![sharing("Graphics", false), card("A Card 12", Some(12 * GB))];
        let given = Given {
            env,
            hardware: hardware(Some(cards), Some(32 * GB)),
            program: ProgramFrom::Nowhere,
            servers,
        };
        let _inside = runtime.enter();
        let told = Arc::clone(told);
        LocalModels::new(
            LocalModelsFrom::Given(Box::new(given)),
            None,
            &dirs.data,
            settings.clone(),
            Works::of_the_host(Box::new(|| ())),
            Box::new(move |state| lock(&told).push(state.clone())),
        )
    }

    fn put(&self, file: &str, name: &str, file_type: u32) {
        fs::write(self.folder.join(file), gguf_model(name, file_type)).unwrap();
    }

    fn last_told(&self) -> LocalModelsState {
        lock(&self.told).last().expect("something was told").clone()
    }
}

#[test]
fn a_look_tells_the_computer_the_folders_and_the_models() {
    let world = World::new();
    world.put("one-q4.gguf", "One", 15);
    world.put("one-q8.gguf", "One", 7);
    world.put("two.gguf", "Two", 15);
    let before = world.models.state();
    assert!(before.looking && before.models.is_empty() && before.folders.is_empty());

    world.models.look();
    let state = world.last_told();
    assert_eq!(state, world.models.state());
    assert!(!state.looking);
    assert_eq!(state.computer.card.as_deref(), Some("a-card-12"));
    assert_eq!(state.computer.memory, Some(32 * GB));
    let models: Vec<_> = state
        .models
        .iter()
        .map(|model| (model.name.as_str(), model.quantization.as_deref()))
        .collect();
    assert_eq!(
        models,
        [
            ("One Q4_K_M", Some("Q4_K_M")),
            ("One Q8_0", Some("Q8_0")),
            ("Two", Some("Q4_K_M")),
        ]
    );
    assert!(state.models.iter().all(|model| {
        model.fit == LocalModelFit::Card
            && model.context_max == Some(40960)
            && model.standing == LocalModelStanding::Unloaded
    }));
    let [folder] = &state.folders[..] else {
        panic!("one folder: {:?}", state.folders);
    };
    assert_eq!(
        (
            folder.name.as_str(),
            folder.own,
            folder.models,
            folder.readable
        ),
        ("my models", true, 3, true)
    );

    // Nothing is told again where nothing changed but that it looked.
    let told = lock(&world.told).len();
    world.models.look();
    let told_again: Vec<bool> = lock(&world.told)[told..]
        .iter()
        .map(|state| state.looking)
        .collect();
    assert_eq!(told_again, [true, false]);
}

#[test]
fn a_folder_that_is_gone_stays_listed_and_says_it_cannot_be_read() {
    let mut world = World::new();
    world.models.look();
    let gone = world.dirs.root().join("gone");
    world.settings.local_model_folders = vec![gone.to_string_lossy().into_owned()];
    world.models.follow(&world.settings);
    world.models.look();
    let folders = world.models.state().folders;
    assert_eq!(folders.len(), 1);
    assert!(folders[0].own && !folders[0].readable);
}

#[test]
fn a_models_options_are_kept_and_change_whether_it_fits() {
    let world = World::new();
    world.put("one.gguf", "One", 15);
    world.models.look();
    let id = world.models.state().models[0].id.clone();
    let options = LocalModelOptions {
        context_size: Some(32768),
        card_limit: Some(GB),
        keep_loaded_minutes: Some(0),
        extra: Some(vec!["--top-k".into(), "20".into()]),
        ..LocalModelOptions::default()
    };
    world
        .models
        .set_options(&id, Some(options.clone()))
        .unwrap();
    assert_eq!(world.last_told().models[0].options, Some(options.clone()));

    let again = World::models(
        &world.runtime,
        &world.dirs,
        &world.settings,
        &world.told,
        Vec::new(),
    );
    again.look();
    assert_eq!(again.state().models[0].options, Some(options));
    // All automatic is none.
    again
        .set_options(&id, Some(LocalModelOptions::default()))
        .unwrap();
    assert_eq!(again.state().models[0].options, None);

    let refused = |options: LocalModelOptions| {
        let LocalModelSetOptionsRequest { id, options } = LocalModelSetOptionsRequest {
            id: id.clone(),
            options: Some(options),
        };
        again.set_options(&id, options).unwrap_err()
    };
    let more = |word: &str| LocalModelOptions {
        extra: Some(vec![word.to_owned()]),
        ..LocalModelOptions::default()
    };
    assert!(refused(more("--a\nhost = 0.0.0.0")).contains("line break"));
    assert!(
        refused(LocalModelOptions {
            context_size: Some(1),
            ..LocalModelOptions::default()
        })
        .contains("context")
    );
    assert_eq!(again.set_options("another", None).unwrap_err(), NOT_HERE);
}

/// A context of so many tokens, with the options model `id` has now.
fn held(world: &World, id: &str, tokens: u64) -> Held {
    let now = lock(&world.models.0.now);
    let entry = now.entry(now.model(id).unwrap());
    let section = preset::section_of(&entry, &now.hardware, &now.settings);
    let options = preset::mark(&section);
    Held { tokens, options }
}

#[test]
fn a_launch_is_told_the_models_and_what_each_holds() {
    let world = World::new();
    world.put("one.gguf", "One", 15);
    world.put("two.gguf", "Two", 15);
    let given = world.models.given(true).expect("it waits for the look");
    let names: Vec<&str> = given.iter().map(|model| model.name.as_str()).collect();
    assert_eq!(names, ["One", "Two"]);
    let (one, two) = (given[0].id.clone(), given[1].id.clone());
    assert_eq!(world.models.name_of(&two).as_deref(), Some("Two"));
    assert_eq!(world.models.name_of("three"), None);
    let holds = |models: &LocalModels| -> Vec<u64> {
        let given = models.given(true).unwrap();
        given.iter().map(|model| model.context).collect()
    };
    assert_eq!(holds(&world.models), [32768, 32768]);

    world.models.0.holds(&one, held(&world, &one, 12345));
    let again = World::models(
        &world.runtime,
        &world.dirs,
        &world.settings,
        &world.told,
        Vec::new(),
    );
    assert_eq!(holds(&again), [12345, 32768]);
    let options = |size| {
        Some(LocalModelOptions {
            context_size: Some(size),
            ..LocalModelOptions::default()
        })
    };
    // No more than the model was trained with.
    again.set_options(&two, options(100_000)).unwrap();
    again.set_options(&one, options(8192)).unwrap();
    assert_eq!(holds(&again), [8192, 40960]);
    again.set_options(&one, None).unwrap();
    assert_eq!(holds(&again), [32768, 40960]);
}

#[test]
fn a_preset_file_is_told_with_what_it_gives_and_read_again_once_it_changed() {
    let mut world = World::new();
    world.put("one.gguf", "One", 15);
    let elsewhere = world.dirs.folder("elsewhere").join("two.gguf");
    fs::write(elsewhere, gguf_model("Two", 15)).unwrap();
    let file = world.dirs.root().join("models.ini");
    let text = "[one]\nctx-size = 8192\n[two]\nmodel = elsewhere/two.gguf\n";
    fs::write(&file, text).unwrap();
    let path = file.to_string_lossy().into_owned();

    world.models.look();
    let before = world.models.state();
    assert_eq!(before.preset, Some(LocalModelPreset::default()));
    assert_eq!(before.models.len(), 1);

    world.settings.local_model_preset = Some(path.clone());
    world.models.follow(&world.settings);
    is_told(&world, |state| state.models.len() == 2);
    let state = world.last_told();
    let used = LocalModelPreset {
        path: Some(path),
        own: true,
        problem: None,
    };
    assert_eq!(state.preset, Some(used.clone()));
    let gives = |state: &LocalModelsState, at: usize| state.models[at].preset.clone();
    assert_eq!(gives(&state, 0).unwrap().context_size, Some(8192));
    assert_eq!(gives(&state, 1), None);
    // What a launch is told of goes by it, but where the user set it.
    let context = |models: &LocalModels| models.given(true).unwrap()[0].context;
    assert_eq!(context(&world.models), 8192);
    let options = LocalModelOptions {
        context_size: Some(4096),
        ..LocalModelOptions::default()
    };
    let one = state.models[0].id.clone();
    world.models.set_options(&one, Some(options)).unwrap();
    assert_eq!(context(&world.models), 4096);
    world.models.set_options(&one, None).unwrap();

    fs::write(&file, "[one]\nctx-size = 16384\n").unwrap();
    assert_eq!(context(&world.models), 16384);
    assert_eq!(world.models.state().models.len(), 1);

    // A broken one is not used, and all else goes on.
    fs::write(&file, "[one\n").unwrap();
    world.models.look();
    let state = world.models.state();
    let problem = state.preset.unwrap().problem;
    let wanted = "Line 1: the section has no ] at its end.";
    assert_eq!(problem.as_deref(), Some(wanted));
    assert_eq!((state.models.len(), &state.models[0].preset), (1, &None));
    assert_eq!(fs::read_to_string(&file).unwrap(), "[one\n");
}

impl World {
    /// With the preset file at the root of its folders, which says `text`.
    fn with_preset(text: &str) -> (Self, PathBuf) {
        let mut world = Self::new();
        let file = world.dirs.root().join("models.ini");
        fs::write(&file, text).unwrap();
        world.settings.local_model_preset = Some(file.to_string_lossy().into_owned());
        world.models.follow(&world.settings);
        (world, file)
    }

    /// The context a launch is told of for the one model there is.
    fn context(&self) -> u64 {
        self.models.given(true).unwrap()[0].context
    }
}

#[test]
fn what_a_context_held_is_forgotten_with_the_options_it_was_measured_with() {
    let (world, file) = World::with_preset("[one]\nctk = f16\n");
    world.put("one.gguf", "One", 15);
    assert_eq!(world.context(), 32768);
    let one = world.models.state().models[0].id.clone();
    let measured = held(&world, &one, 12345);
    world.models.0.holds(&one, measured);
    assert_eq!(world.context(), 12345);

    fs::write(&file, "[one]\nctx-size = 8192\n").unwrap();
    assert_eq!(world.context(), 8192);
    // It was loaded before the edit, and measured after it.
    world.models.0.holds(&one, measured);
    assert_eq!(world.context(), 8192);
    // So it is for a host that starts later.
    let again = World::models(
        &world.runtime,
        &world.dirs,
        &world.settings,
        &world.told,
        Vec::new(),
    );
    assert_eq!(again.given(true).unwrap()[0].context, 8192);

    // While it is in memory it holds what it holds.
    lock(&world.models.0.now).holding = Some((one, 12345));
    assert_eq!(world.context(), 12345);
    world.models.0.stands_otherwise();
    assert_eq!(world.context(), 8192);
}

#[test]
fn a_model_in_memory_stays_until_it_is_put_away_though_the_file_drops_it() {
    let (world, file) = World::with_preset("[two]\nmodel = two.gguf\nc = 8192\n");
    fs::write(world.dirs.root().join("two.gguf"), gguf_model("Two", 15)).unwrap();
    world.models.look();
    let id = world.models.state().models[0].id.clone();
    for text in ["[*]\ntemp = 1\n", "[two\n"] {
        fs::write(&file, text).unwrap();
        let in_folders = Found::default();
        let mut read = Preset::default();
        match preset_file::read(&file, Path::new("")) {
            Ok(file) => (_, read.sets) = file.among(&Finder::default(), &in_folders, &false.into()),
            Err(why) => read.problem = Some(why),
        }
        let mut now = lock(&world.models.0.now);
        let all = in_folders.clone();
        now.take(in_folders, all, HashSet::new(), read, Some(id.clone()));
        let plan = plan(&now);
        assert_eq!(plan.models.len(), 1);
        assert_eq!(plan.models[0].entry.file.context_size, Some(8192));
        assert!(!now.let_go_but(Some(&id)));
    }
    // One whose own file was deleted does not stay.
    assert!(!world.models.0.is_deleted(&id));
    fs::remove_file(world.dirs.root().join("two.gguf")).unwrap();
    assert!(world.models.0.is_deleted(&id));
    world.models.0.stands_otherwise();
    assert_eq!(world.models.state().models, []);
}

#[test]
fn a_model_of_a_folder_goes_with_it_though_it_is_in_memory() {
    let (world, _) = World::with_preset("[one]\nc = 8192\n");
    world.put("one.gguf", "One", 15);
    world.models.look();
    let id = world.models.state().models[0].id.clone();
    let mut now = lock(&world.models.0.now);
    let (none, read) = (Found::default(), Preset::default());
    now.take(none.clone(), none, HashSet::new(), read, Some(id));
    assert_eq!(plan(&now).models.len(), 0);
}

#[test]
fn a_load_waits_for_the_preset_file_but_not_without_end() {
    let (mut world, file) = World::with_preset("[one]\nc = 4096\n");
    world.put("one.gguf", "One", 15);
    assert_eq!(world.context(), 4096);
    let inner = Arc::clone(&world.models.0);
    let context = || {
        let now = lock(&inner.now);
        now.context_of(&now.models()[0])
    };
    let reads = lock(&inner.reading_preset);
    fs::write(&file, "[one]\nc = 16384\n").unwrap();
    let waits = world.runtime.spawn(Arc::clone(&inner).preset_as_it_is());
    drop(reads);
    world.runtime.block_on(waits).unwrap();
    assert_eq!(context(), 16384);

    let works = Works {
        patience: Patience {
            file: Duration::from_millis(1),
            ..Patience::default()
        },
        ..world
            .runtime
            .block_on(async { Works::of_the_host(Box::new(|| ())) })
    };
    world.models = LocalModels::new(
        LocalModelsFrom::Given(Box::default()),
        None,
        &world.dirs.data,
        world.settings.clone(),
        works,
        Box::new(|_| ()),
    );
    assert_eq!(world.context(), 16384);
    let inner = Arc::clone(&world.models.0);
    let reads = lock(&inner.reading_preset);
    fs::write(&file, "[one]\nc = 2048\n").unwrap();
    let as_it_is = || world.runtime.block_on(Arc::clone(&inner).preset_as_it_is());
    as_it_is();
    assert!(inner.preset_stalls.load(Ordering::SeqCst));
    // The next does not wait at all.
    as_it_is();
    drop(reads);
    let deadline = std::time::Instant::now() + crate::testkit::PATIENCE;
    while inner.preset_stalls.load(Ordering::SeqCst) {
        assert!(std::time::Instant::now() < deadline, "it stalls for ever");
        std::thread::yield_now();
    }
    assert_eq!(world.context(), 2048);
}

#[test]
fn the_environments_preset_file_is_used_where_none_is_chosen() {
    let world = World::new();
    world.put("one.gguf", "One", 15);
    let file = world.dirs.root().join("theirs.ini");
    fs::write(&file, "[*]\ntemp = 0.5\n").unwrap();
    let env = |path: &Path| UserEnv {
        home: None,
        // Windows has its names in any case.
        vars: [(PRESET_VARIABLE.to_lowercase().into(), path.into())].into(),
    };
    let models = |env: UserEnv, settings: &HostSettings| {
        let models = World::models_in(
            env,
            &world.runtime,
            &world.dirs,
            settings,
            &world.told,
            Vec::new(),
        );
        models.look();
        models.state()
    };
    let state = models(env(&file), &world.settings);
    let preset = state.preset.unwrap();
    assert_eq!(preset.path.as_deref(), file.to_str());
    assert!(!preset.own && preset.problem.is_none());
    let extra = state.models[0].preset.clone().unwrap().extra.unwrap();
    assert_eq!(extra, ["--temperature", "0.5"]);

    // Nobody knows what folder this one is from.
    let state = models(env(Path::new("theirs.ini")), &world.settings);
    assert_eq!(state.preset, Some(LocalModelPreset::default()));

    let chosen = world.dirs.root().join("chosen.ini");
    let settings = HostSettings {
        local_model_preset: Some(chosen.to_string_lossy().into_owned()),
        ..world.settings.clone()
    };
    let preset = models(env(&file), &settings).preset.unwrap();
    assert!(preset.own);
    assert_eq!(preset.problem.as_deref(), Some("The file is not there."));
}

#[test]
fn the_card_in_use_is_the_users_or_the_largest_of_its_own_memory() {
    let cards = [
        sharing("Graphics", false),
        card("Card", Some(8 * GB)),
        card("Card", Some(16 * GB)),
    ];
    assert_eq!(computer::card_ids(&cards), ["graphics", "card", "card-2"]);
    let chosen = |setting: &str| computer::chosen(&cards, setting);
    assert_eq!(chosen(LOCAL_MODEL_CARD_AUTOMATIC), Some(2));
    assert_eq!(chosen("card"), Some(1));
    assert_eq!(chosen("graphics"), Some(0));
    assert_eq!(chosen(LOCAL_MODEL_CARD_NONE), None);
    assert_eq!(chosen("taken-out"), Some(2), "a card that is gone");
    let own = |cards: &[Card]| computer::chosen(cards, LOCAL_MODEL_CARD_AUTOMATIC);
    assert_eq!(own(&cards[..1]), None, "the processor is as fast");
    assert_eq!(own(&[sharing("Apple M4", true)]), Some(0));
    let words = [card("None", None), card("", None), card("Automatic", None)];
    assert_eq!(
        computer::card_ids(&words),
        ["none-2", "card", "automatic-2"]
    );
}

#[test]
fn a_model_fits_the_card_the_memory_or_neither() {
    use LocalModelFit::{Card, Partly, TooBig, Unknown};
    let fit = |gb: u64, hardware: &Hardware, settings: &HostSettings| {
        computer::fit(gb * GB, None, hardware, settings)
    };
    let automatic = defaults();
    let computer = hardware(Some(vec![card("Card", Some(12 * GB))]), Some(32 * GB));
    assert_eq!(fit(9, &computer, &automatic), Card);
    // It would fill the card to the last.
    assert_eq!(fit(11, &computer, &automatic), Partly);
    assert_eq!(fit(28, &computer, &automatic), Partly);
    assert_eq!(fit(40, &computer, &automatic), TooBig);

    let limited = HostSettings {
        local_model_memory_limit: Some(4 * GB),
        ..defaults()
    };
    assert_eq!(fit(28, &computer, &limited), TooBig);
    let own_limit = LocalModelOptions {
        memory_limit: Some(24 * GB),
        ..LocalModelOptions::default()
    };
    let own = computer::fit(28 * GB, Some(&own_limit), &computer, &limited);
    assert_eq!(own, Partly);

    let processor = HostSettings {
        local_model_card: LOCAL_MODEL_CARD_NONE.to_owned(),
        ..defaults()
    };
    assert_eq!(fit(9, &computer, &processor), Partly);
    assert_eq!(fit(28, &computer, &processor), TooBig);

    // Its graphics work in the same memory, which is not counted twice.
    let mut apple = sharing("Apple M4", true);
    apple.memory = Some(24 * GB);
    let apple = hardware(Some(vec![apple]), Some(32 * GB));
    assert_eq!(fit(20, &apple, &automatic), Card);
    assert_eq!(fit(28, &apple, &automatic), TooBig);

    assert_eq!(fit(1, &hardware(None, Some(32 * GB)), &automatic), Unknown);
    assert_eq!(fit(1, &hardware(None, Some(32 * GB)), &processor), Partly);
    assert_eq!(fit(1, &hardware(Some(vec![]), None), &automatic), Unknown);
    let silent = hardware(Some(vec![card("Card", None)]), Some(32 * GB));
    assert_eq!(fit(1, &silent, &automatic), Unknown);
}

fn is_told(world: &World, wanted: impl Fn(&LocalModelsState) -> bool) {
    let deadline = std::time::Instant::now() + crate::testkit::PATIENCE;
    while !lock(&world.told).last().is_some_and(&wanted) {
        assert!(std::time::Instant::now() < deadline, "it was not told");
        std::thread::yield_now();
    }
}

#[test]
fn a_servers_models_are_listed_with_the_files_and_need_no_program() {
    let ollama = FakeModelServer::ollama();
    let world = World::with_servers(vec![Usual {
        kind: servers::Kind::Ollama,
        port: ollama.port(),
    }]);
    world.put("one.gguf", "One", 15);
    world.models.look();
    let state = world.models.state();
    let listed: Vec<_> = state
        .models
        .iter()
        .map(|model| (model.name.as_str(), model.server.as_deref(), model.fit))
        .collect();
    assert_eq!(
        listed,
        [
            ("One", None, LocalModelFit::Card),
            ("plain:8b", Some("Ollama"), LocalModelFit::Unknown),
            ("writer", Some("Ollama"), LocalModelFit::Unknown),
        ]
    );
    assert_eq!(state.servers.len(), 1);
    let given = world.models.given(true).unwrap();
    let ids: Vec<_> = given.iter().map(|model| model.id.as_str()).collect();
    assert_eq!(ids[1..], ["ollama/plain:8b", "ollama/writer:latest"]);

    let refused = world.models.set_options("ollama/plain:8b", None);
    assert_eq!(
        refused.unwrap_err(),
        "Ollama runs this model, so its options are set there."
    );
    assert_eq!(
        world.models.unload("ollama/plain:8b").unwrap_err(),
        "Ollama runs this model, so it is unloaded there."
    );
}

#[test]
fn servers_are_asked_with_a_look_or_a_change_of_them_and_never_otherwise() {
    let (ollama, other) = (FakeModelServer::ollama(), FakeModelServer::other());
    let mut world = World::with_servers(vec![Usual {
        kind: servers::Kind::Ollama,
        port: ollama.port(),
    }]);
    world.models.look();
    let looks = || {
        let asked = ollama.asked();
        asked.iter().filter(|asked| asked.what == "GET /").count()
    };
    assert_eq!(looks(), 1);
    world.models.given(true).unwrap();
    world.models.follow(&world.settings);
    assert_eq!(looks(), 1);

    world.settings.local_model_servers = vec![other.address()];
    world.models.follow(&world.settings);
    is_told(&world, |state| {
        let servers = &state.servers;
        servers.len() == 2 && servers[1].own && servers[1].models == 1
    });
    // One that is taken away is gone at once.
    world.settings.local_model_servers = Vec::new();
    world.models.follow(&world.settings);
    let state = world.models.state();
    assert_eq!((state.servers.len(), state.models.len()), (1, 2));
}

#[test]
fn a_server_that_stalls_holds_up_none_of_the_others() {
    let (ollama, stalled, other) = (
        FakeModelServer::ollama(),
        FakeModelServer::other(),
        FakeModelServer::other(),
    );
    stalled.stall("GET ");
    let mut world = World::with_servers(vec![Usual {
        kind: servers::Kind::Ollama,
        port: ollama.port(),
    }]);
    world.settings.local_model_servers = vec![stalled.address()];
    world.models.follow(&world.settings);
    let standings = |state: &LocalModelsState| -> Vec<_> {
        let servers = state.servers.iter();
        servers
            .map(|server| (server.address.clone(), server.standing, server.models))
            .collect()
    };
    let looking = (stalled.address(), LocalModelServerStanding::Looking, 0);
    // It is there, to be removed, before anything was asked.
    assert_eq!(
        standings(&world.models.state()),
        std::slice::from_ref(&looking)
    );

    let answers = |server: &FakeModelServer, models: u32| {
        (server.address(), LocalModelServerStanding::Answers, models)
    };
    std::thread::scope(|scope| {
        scope.spawn(|| world.models.look());
        let some = [answers(&ollama, 2), looking.clone()];
        is_told(&world, |state| standings(state) == some);

        // One that is added meanwhile does not wait for it.
        let mut settings = world.settings.clone();
        settings.local_model_servers.push(other.address());
        world.models.follow(&settings);
        let all = [answers(&ollama, 2), looking.clone(), answers(&other, 1)];
        is_told(&world, |state| standings(state) == all);
        stalled.hang_up();
    });
    let silent = (stalled.address(), LocalModelServerStanding::Silent, 0);
    assert_eq!(standings(&world.models.state())[1], silent);
}

#[test]
fn a_launch_asks_a_server_that_was_away_again() {
    let mut ollama = FakeModelServer::ollama();
    let world = World::with_servers(vec![Usual {
        kind: servers::Kind::Ollama,
        port: ollama.port(),
    }]);
    ollama.quit();
    world.models.look();
    assert_eq!(
        world.models.find("ollama/writer:latest").unwrap_err(),
        "Ollama does not answer."
    );
    ollama.listen();
    let found = world.models.find("ollama/writer:latest").unwrap();
    assert_eq!(found.name, "writer");
    assert_eq!(
        world.models.name_of("ollama/writer:latest").as_deref(),
        Some("writer")
    );
}
