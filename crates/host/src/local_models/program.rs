//! llama.cpp's server: the user's own, where they located it or on their
//! `PATH`, where it is new enough; else the publisher's build for this
//! computer's card, downloaded when a user asks for it.
//!
//! The builds are named here, each file by its size and SHA-256, and nothing
//! else is ever downloaded. All of it goes into a folder of Floti's own, which
//! [`OURS`] is in: in one that is somebody else's nothing is written, run or
//! deleted. The builds come as archives. Each is hashed again right before it
//! is unpacked into a folder of its own beside them, and is then deleted. In
//! that folder [`MARK`] names every file that was unpacked, and says at its end
//! that it is whole. Only files it names are deleted. A build that is whole is
//! trusted from then on, as any installed program is.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use floti_protocol::channels::workspace::{
    HostSettings, LOCAL_MODEL_CARD_AUTOMATIC, LOCAL_MODEL_CARD_NONE,
};
use url::Url;

use super::computer::{self, Hardware};
use crate::agent::ask;
use crate::downloads::{self, Ended, Files, Means, Piece};
use crate::platform::graphics::{Card, Cuda};
use crate::platform::launcher::{self, FileIdentity, ProgramLauncher};
use crate::platform::links;
use crate::update::network::Stop;

/// The publisher's build Floti downloads, and the oldest of a user's own that
/// does all that is asked of it.
const BUILD: u32 = 13368;
const VERSION: &str = "1.2.0";

/// The major version of CUDA its builds are for.
const CUDA: u32 = 13;

/// The program's name on a `PATH`, and in an archive without its ending.
const SERVER: &str = "llama-server";

/// Where in a folder the user located the server may be, no deeper.
const WITHIN: [&[&str]; 4] = [
    &[],
    &["bin"],
    &["build", "bin"],
    &["build", "bin", "Release"],
];

/// What Floti's folder is called in one the user chose.
const FOLDER: &str = "Floti llama.cpp";

/// The file that says a folder is Floti's, and what is in it.
const OURS: &str = "floti.txt";
const OURS_SAYS: &str = "Floti keeps the llama.cpp it downloaded in this folder.\n";

/// The file that lists an unpacked build, and its first line.
const MARK: &str = "floti-build.txt";
const MARK_SAYS: &str = "Unpacked by Floti, which deletes the files named here.";

/// How long a program may take to say its version: one whose files were not
/// read for long needs a while on a hard disk.
const VERSION_PATIENCE: Duration = Duration::from_secs(60);

/// The file beside the builds that says the one for CUDA found no card here.
const NO_CUDA: &str = "floti-no-cuda.txt";

/// How much more an unpacked build takes than its archives.
const UNPACKED: u64 = 3;

/// Where a host's llama.cpp comes from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ProgramFrom {
    /// There is none: what a test's host has unless it brings a fake.
    #[default]
    Nowhere,
    /// The user's `PATH`, else what this build of Floti names.
    Published,
    Given {
        /// The user's own.
        own: Option<PathBuf>,
        /// The archives to download: those for CUDA, where some are, unless
        /// they are not wanted.
        archives: Option<Vec<Piece>>,
    },
}

/// A user's own llama.cpp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Own {
    pub path: PathBuf,
    pub version: String,
    /// The user located it.
    pub located: bool,
}

/// What a look for a user's own llama.cpp found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Theirs {
    pub own: Option<Own>,
    /// The one the user located is not there, or does not do any more.
    pub lost: bool,
}

/// The version each program of a user's own said last, where it is new enough,
/// for the file it was then.
#[derive(Debug, Default)]
pub struct Asked(Mutex<HashMap<PathBuf, (FileIdentity, Option<String>)>>);

impl Asked {
    /// The version of the program at `path`, where it is new enough. It can
    /// take long: the program is run to be asked.
    fn new_enough(&self, path: &Path) -> Option<String> {
        let identity = FileIdentity::of(path);
        let mut asked = self.0.lock().unwrap_or_else(|held| held.into_inner());
        if let Some((was, version)) = asked.get(path)
            && Some(was) == identity.as_ref()
        {
            return version.clone();
        }
        let version = version(path).filter(|version| too_old(version).is_none());
        if let Some(identity) = identity {
            asked.insert(path.to_owned(), (identity, version.clone()));
        }
        version
    }
}

/// The program at `path`, which is it or a folder it is in, once it has
/// answered as one that is new enough. Else why not, as a sentence. It can
/// take long.
pub fn locate(path: &Path) -> Result<PathBuf, String> {
    let program = server_at(path).ok_or("There is no llama-server in that folder.")?;
    let version = version(&program).ok_or("llama-server did not start.")?;
    too_old(&version).map_or(Ok(program), Err)
}

/// `path` where it is a file, else the server in the folder it is.
fn server_at(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_owned());
    }
    let places = WITHIN.iter().map(|within| {
        let folder = within
            .iter()
            .fold(path.to_owned(), |at, part| at.join(part));
        server_in(&folder)
    });
    let mut there = places.filter(|server| server.is_file());
    there.next()
}

/// Why a program that says `version` will not do, or `None` where it does.
fn too_old(version: &str) -> Option<String> {
    let is = match build_of(version) {
        Some(build) if build >= BUILD => return None,
        Some(build) => format!("build {build}"),
        None => format!("version {version}"),
    };
    Some(format!(
        "That llama-server is too old: it is {is}, and the oldest that works is build {BUILD}."
    ))
}

impl ProgramFrom {
    /// The user's own that is new enough: the one at `located`, else the one
    /// on their `PATH`. It can take long.
    pub fn own(&self, located: Option<&Path>, asked: &Asked) -> Theirs {
        let own = |path: PathBuf, located: bool| {
            Some(Own {
                version: asked.new_enough(&path)?,
                path,
                located,
            })
        };
        if let Some(found) = located.and_then(|path| own(path.to_owned(), true)) {
            return Theirs {
                own: Some(found),
                lost: false,
            };
        }
        let on_path = match self {
            Self::Nowhere => None,
            Self::Published => launcher::Native.find(SERVER.as_ref()),
            Self::Given { own, .. } => own.clone(),
        };
        Theirs {
            own: on_path.and_then(|path| own(path, false)),
            lost: located.is_some(),
        }
    }

    /// The archives for this computer, or `None` where there are none.
    /// Without those for `cuda` where its build found no card.
    pub fn archives(
        &self,
        hardware: &Hardware,
        settings: &HostSettings,
        cuda: bool,
    ) -> Option<Vec<Piece>> {
        match self {
            Self::Nowhere => None,
            Self::Published => {
                let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
                let runs_on = match runs_on(hardware, settings) {
                    RunsOn::Cuda if !cuda => RunsOn::Vulkan,
                    runs_on => runs_on,
                };
                published(os, arch, runs_on)
            }
            Self::Given { archives, .. } => {
                let (with, without): (Vec<_>, Vec<_>) =
                    archives.clone()?.into_iter().partition(is_for_cuda);
                Some(if cuda && !with.is_empty() {
                    with
                } else {
                    without
                })
            }
        }
    }
}

/// What the program at `path` says its version is.
fn version(path: &Path) -> Option<String> {
    let args = ["--version".into()];
    let asked = ask::ask(&path.into(), &args, &[], VERSION_PATIENCE);
    let answer = asked.answer()?;
    let mut said = answer.stderr.lines().chain(answer.stdout.lines());
    said.find_map(|line| line.trim().strip_prefix("version:"))
        .map(|version| version.trim().to_owned())
}

/// The number of the build in what it says: `1.2.0 (build 13368, commit …)`,
/// or `13368 (…)` of one before those had versions.
fn build_of(version: &str) -> Option<u32> {
    let number = match version.split_once("build ") {
        Some((_, rest)) => rest,
        None => version,
    };
    let digits: String = number.chars().take_while(char::is_ascii_digit).collect();
    let after = number[digits.len()..].chars().next();
    // `1.2.0` alone names no build.
    (after != Some('.')).then(|| digits.parse().ok()).flatten()
}

/// What a build has to run on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunsOn {
    Processor,
    Vulkan,
    Cuda,
}

/// What the card in use runs. The builds are for the CUDA drivers of
/// [`CUDA`] on, and Vulkan does nearly as well on an older one.
fn runs_on(hardware: &Hardware, settings: &HostSettings) -> RunsOn {
    let cards = hardware.cards();
    // The build for a card runs without one too, so choosing none needs no
    // other.
    let setting = match settings.local_model_card.as_str() {
        LOCAL_MODEL_CARD_NONE => LOCAL_MODEL_CARD_AUTOMATIC,
        setting => setting,
    };
    let Some(at) = computer::chosen(cards, setting) else {
        return RunsOn::Processor;
    };
    match &cards[at] {
        Card {
            cuda: Cuda::Runs { major, .. },
            ..
        } if *major >= CUDA => RunsOn::Cuda,
        Card {
            vulkan: Some(false),
            ..
        } => RunsOn::Processor,
        _ => RunsOn::Vulkan,
    }
}

fn is_for_cuda(archive: &Piece) -> bool {
    archive.name.contains("-cuda-") || archive.name.starts_with("cudart-")
}

/// A file as the publisher names it.
struct Archive {
    os: &'static str,
    arch: &'static str,
    runs_on: RunsOn,
    name: &'static str,
    bytes: u64,
    sha256: &'static str,
}

macro_rules! archives {
    ($($os:literal $arch:literal $runs_on:expr, $name:literal, $bytes:literal, $sha256:literal;)*) => {
        &[$(Archive {
            os: $os, arch: $arch, runs_on: $runs_on, name: $name, bytes: $bytes, sha256: $sha256,
        }),*]
    };
}

/// Every archive of [`BUILD`] Floti knows. CUDA's own libraries are a second
/// file, which goes into the same folder.
const ARCHIVES: &[Archive] = archives![
    "windows" "x86_64" RunsOn::Processor, "llama-b13368-bin-win-cpu-x64.zip", 27_446_602, "6ddc1b22f4d41c191097cb1474e6ccc64d76f006c2b178cb04c61e64cddc103f";
    "windows" "x86_64" RunsOn::Vulkan, "llama-b13368-bin-win-vulkan-x64.zip", 30_696_248, "77549767d85ad0fa04d8c5823394baad7b24ee032e2f444b065c65d51e125a07";
    "windows" "x86_64" RunsOn::Cuda, "llama-b13368-bin-win-cuda-13.5-x64.zip", 229_711_961, "587ec596e095bfdfa796197e47a8cd7116e580bf654d853f46fa5dd6e4efe70e";
    "windows" "x86_64" RunsOn::Cuda, "cudart-llama-bin-win-cuda-13.5-x64.zip", 426_314_199, "c2bf4cc202bfbaaa7a0b75f5082457c3811326947bb216059b72839d844e9cba";
    "windows" "aarch64" RunsOn::Processor, "llama-b13368-bin-win-cpu-arm64.zip", 15_285_060, "657c75770f99e64ad1be8714244af0889e68fa77cb12fc080867e497286c7598";
    "windows" "aarch64" RunsOn::Vulkan, "llama-b13368-bin-win-vulkan-arm64.zip", 18_888_251, "2ec662c8493b390b331fd7ac5162a7841f8c41555422f30767326817c0947400";
    "windows" "aarch64" RunsOn::Cuda, "llama-b13368-bin-win-cuda-13.5-arm64.zip", 216_817_086, "f3c6af15f4eedbeeb960a9c926150a4ef8585be1f25088a3e18315959ecfa53c";
    "windows" "aarch64" RunsOn::Cuda, "cudart-llama-bin-win-cuda-13.5-arm64.zip", 278_821_062, "f89e7b2457f627d052dd99f42205ddfd01964454809754cdc649cffc74320dca";
    "macos" "aarch64" RunsOn::Processor, "llama-b13368-bin-macos-arm64.tar.gz", 17_629_551, "615d610946ca893197d29d6fe4fced29db4a65aafc06c6883617902cdf8b066c";
    "linux" "x86_64" RunsOn::Processor, "llama-b13368-bin-ubuntu-x64.tar.gz", 24_501_903, "20bc773e5520fd593df1cd7f51d9845f4b7e565296fbda940db739727358ba83";
    "linux" "x86_64" RunsOn::Vulkan, "llama-b13368-bin-ubuntu-vulkan-x64.tar.gz", 29_003_767, "cf3808175fe69d93f2b5283a9585638603cb61a7b4e6bb7e03fc2f8994ebddd5";
    "linux" "x86_64" RunsOn::Cuda, "llama-b13368-bin-ubuntu-cuda-13.5-x64.tar.gz", 227_579_048, "5e02a5c20816617e12a1a80bccb28adb796effd60a277280bedece458d7f3ebd";
    "linux" "x86_64" RunsOn::Cuda, "cudart-llama-b13368-bin-ubuntu-cuda-13.5-x64.tar.gz", 444_080_035, "23b3f4a151e762dc15690450a4504b6d0e32cce441a6b6fbe9ae9c5cb3cb875d";
    "linux" "aarch64" RunsOn::Processor, "llama-b13368-bin-ubuntu-arm64.tar.gz", 19_904_357, "d8d87879ea308f4f3e6bfcd2ed2b913e39da20d1da890958607be6aa51494580";
    "linux" "aarch64" RunsOn::Vulkan, "llama-b13368-bin-ubuntu-vulkan-arm64.tar.gz", 24_392_530, "fc115b1915440b027e787cbeb323afca71c79f461ac3e264f0df744b0c4f31be";
    "linux" "aarch64" RunsOn::Cuda, "llama-b13368-bin-ubuntu-cuda-13.5-arm64.tar.gz", 222_838_975, "0fbf1afb636afa30ec80a8b9c2befd03c2a1e73d4fa9ebd3778fa2d69ff2242e";
    "linux" "aarch64" RunsOn::Cuda, "cudart-llama-b13368-bin-ubuntu-cuda-13.5-arm64.tar.gz", 559_874_467, "256a0f9dd41147b7d6cee13a6f949b3d6a3500123a3b187695cec4566cb3257d";
];

/// The archives for a computer whose card runs `wanted`: those for CUDA, else
/// for Vulkan, else for the processor. The one for a Mac runs on both.
fn published(os: &str, arch: &str, wanted: RunsOn) -> Option<Vec<Piece>> {
    let here = || {
        ARCHIVES
            .iter()
            .filter(|archive| (archive.os, archive.arch) == (os, arch))
    };
    let less = match wanted {
        RunsOn::Cuda => &[RunsOn::Cuda, RunsOn::Vulkan, RunsOn::Processor][..],
        RunsOn::Vulkan => &[RunsOn::Vulkan, RunsOn::Processor],
        RunsOn::Processor => &[RunsOn::Processor],
    };
    let runs_on = less
        .iter()
        .find(|one| here().any(|archive| archive.runs_on == **one))?;
    here()
        .filter(|archive| archive.runs_on == *runs_on)
        .map(|archive| {
            Some(Piece {
                name: archive.name.to_owned(),
                url: Url::parse(&format!(
                    "https://github.com/ggml-org/llama.cpp/releases/download/b{BUILD}/{}",
                    archive.name
                ))
                .ok()?,
                bytes: archive.bytes,
                sha256: archive.sha256.to_owned(),
                program: false,
            })
        })
        .collect()
}

/// A downloaded llama.cpp, in a folder of Floti's own.
#[derive(Debug, Clone)]
pub struct Downloaded {
    files: Files,
    folder: PathBuf,
}

impl Downloaded {
    /// In `folder`, which is Floti's or not there yet.
    pub fn new(folder: PathBuf) -> Self {
        Self {
            files: Files::new(folder.clone(), "llama.cpp"),
            folder,
        }
    }

    /// In a folder of Floti's in `chosen`, which is the user's.
    pub fn within(chosen: &Path) -> Self {
        Self::new(chosen.join(FOLDER))
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Whether the folder is there, and Floti made it.
    fn is_ours(&self) -> bool {
        !links::is_link(&self.folder) && is_file(&self.folder.join(OURS))
    }

    /// Makes the folder. One that is there, holds something and is not
    /// Floti's stays as it is.
    fn make_ours(&self) -> Result<(), Ended> {
        if self.is_ours() {
            return Ok(());
        }
        let unmade = |err: io::Error| Ended::Failed(not_unpacked(&err));
        let is_empty = || fs::read_dir(&self.folder).is_ok_and(|mut all| all.next().is_none());
        match fs::symlink_metadata(&self.folder) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                fs::create_dir_all(&self.folder).map_err(unmade)?;
            }
            Err(err) => return Err(unmade(err)),
            Ok(_) if !links::is_link(&self.folder) && is_empty() => {}
            Ok(_) => {
                return Err(Ended::Failed(format!(
                    "There is already something else at {}. Choose another folder for llama.cpp.",
                    self.folder.display()
                )));
            }
        }
        let mut mark = File::create_new(self.folder.join(OURS)).map_err(unmade)?;
        mark.write_all(OURS_SAYS.as_bytes()).map_err(unmade)
    }

    /// Where `archives` are unpacked: a folder of their own, by the first's
    /// name.
    fn place(&self, archives: &[Piece]) -> Option<PathBuf> {
        let name = &archives.first()?.name;
        let name = name
            .strip_suffix(".zip")
            .or_else(|| name.strip_suffix(".tar.gz"))?;
        Some(self.folder.join(name))
    }

    /// The server, where `archives` were unpacked whole.
    pub fn server(&self, archives: &[Piece]) -> Option<PathBuf> {
        let place = self.place(archives).filter(|_| self.is_ours())?;
        let build = Build::read(&place)?;
        let server = server_in(&place);
        (build.whole && build.archives == named(archives) && is_file(&server)).then_some(server)
    }

    /// Whether the build for CUDA may do here: it was not tried, or it found
    /// the card.
    pub fn may_use_cuda(&self) -> bool {
        !(self.is_ours() && is_file(&self.folder.join(NO_CUDA)))
    }

    /// Asks the build unpacked from `archives` for its cards, where it is for
    /// CUDA: without what it needs of the driver it starts all the same, and
    /// runs models on the processor. `false` is a build another has to stand
    /// in for, which is remembered until llama.cpp is deleted. It can take
    /// long.
    pub fn finds_its_card(&self, archives: &[Piece]) -> io::Result<bool> {
        let Some(server) = self
            .server(archives)
            .filter(|_| archives.iter().any(is_for_cuda))
        else {
            return Ok(true);
        };
        let args = ["--list-devices".into()];
        let asked = ask::ask(&server.as_path().into(), &args, &[], VERSION_PATIENCE);
        let finds = asked.answer().is_some_and(|answer| {
            let mut lines = answer.stdout.lines().chain(answer.stderr.lines());
            lines.any(|line| line.trim().starts_with("CUDA"))
        });
        if !finds {
            let none = self.folder.join(NO_CUDA);
            downloads::remove(&none)?;
            File::create_new(none)?;
        }
        Ok(finds)
    }

    /// The version that is downloaded.
    pub fn version() -> &'static str {
        VERSION
    }

    /// How much of `archives` is here.
    pub fn here(&self, archives: &[Piece]) -> u64 {
        if self.is_ours() {
            self.files.here(archives)
        } else {
            0
        }
    }

    /// Downloads and unpacks `archives`.
    pub fn complete(&self, archives: &[Piece], means: &mut Means<'_>) -> Result<(), Ended> {
        let unpacked = |err: io::Error| Ended::Failed(not_unpacked(&err));
        let place = self
            .place(archives)
            .ok_or_else(|| unpacked(io::Error::other("it is of no kind Floti knows")))?;
        self.make_ours()?;
        self.files.complete(archives, means)?;
        let bytes: u64 = archives.iter().map(|archive| archive.bytes).sum();
        if means
            .disk
            .free(&self.folder)
            .is_some_and(|free| free < bytes.saturating_mul(UNPACKED))
        {
            return Err(Ended::Failed(format!(
                "There is not enough room on this disk: {} MB are needed to unpack it.",
                bytes.saturating_mul(UNPACKED).div_ceil(1_000_000)
            )));
        }
        let mut new = place.clone().into_os_string();
        new.push(".new");
        let new = PathBuf::from(new);
        self.clear(&new).map_err(unpacked)?;
        fs::create_dir(&new).map_err(unpacked)?;
        let mut into = Unpacked::new(&new).map_err(unpacked)?;
        for archive in archives {
            let mut file = File::open(self.folder.join(&archive.name)).map_err(unpacked)?;
            // What it was when it came does not say what it is now. The same
            // open file is unpacked, so another in its place is never read.
            let hash = downloads::hash_of_file(&mut file, means.stop)?;
            if hash.as_ref() != Some(&archive.sha256) {
                self.files.remove(archives).map_err(unpacked)?;
                let why = "llama.cpp was changed after it was downloaded. Download it again.";
                return Err(Ended::Failed(why.to_owned()));
            }
            file.rewind().map_err(unpacked)?;
            let is_zip = archive.name.ends_with(".zip");
            into.unpack(file, is_zip, means.stop).map_err(|err| {
                if means.stop.is_asked() {
                    Ended::Stopped
                } else {
                    unpacked(err)
                }
            })?;
        }
        let server = server_in(&new);
        if !is_file(&server) {
            return Err(unpacked(io::Error::other("it has no llama-server")));
        }
        means.disk.let_run(&server).map_err(unpacked)?;
        into.finish(archives).map_err(unpacked)?;
        self.clear(&place).map_err(unpacked)?;
        fs::rename(&new, &place).map_err(unpacked)?;
        // What they held is in place.
        self.files.remove(archives).map_err(unpacked)
    }

    /// Deletes every build that was unpacked here, and what was downloaded.
    /// What is not Floti's stays, and the folder with it.
    pub fn remove(&self, archives: &[Piece]) -> io::Result<()> {
        if !self.is_ours() {
            return Ok(());
        }
        self.files.remove(archives)?;
        downloads::remove(&self.folder.join(NO_CUDA))?;
        for build in self.builds() {
            self.clear(&build)?;
        }
        let is_all = fs::read_dir(&self.folder)?
            .flatten()
            .all(|entry| entry.file_name() == OURS);
        if is_all {
            downloads::remove(&self.folder.join(OURS))?;
            remove_empty(&self.folder)?;
        }
        Ok(())
    }

    /// The folders of the builds here but the one of `archives`.
    pub fn others(&self, archives: &[Piece]) -> Vec<PathBuf> {
        let one = self.place(archives);
        let mut builds = self.builds();
        builds.retain(|build| Some(build) != one.as_ref());
        builds
    }

    fn builds(&self) -> Vec<PathBuf> {
        if !self.is_ours() {
            return Vec::new();
        }
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        entries
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("llama-b"))
            .map(|entry| entry.path())
            .filter(|path| Build::read(path).is_some())
            .collect()
    }

    /// Deletes the build at `path`: the files its list names, and the folder
    /// once it is empty.
    pub fn clear(&self, path: &Path) -> io::Result<()> {
        if links::is_link(path) {
            return Err(io::Error::other("a link is in its place"));
        }
        if !path.exists() {
            return Ok(());
        }
        let Some(build) = Build::read(path) else {
            let foreign = |_| io::Error::other("another folder is in its place");
            return fs::remove_dir(path).map_err(foreign);
        };
        for name in build.files {
            let file = path.join(&name);
            // A folder of that name was not unpacked, nor is a name one that
            // leads elsewhere.
            if is_plain(&name) && !(file.is_dir() && !links::is_link(&file)) {
                downloads::remove(&file)?;
            }
        }
        // Last, so that what is left of one that broke off is still known.
        downloads::remove(&path.join(MARK))?;
        remove_empty(path)
    }
}

/// Removes the folder at `path`, unless something is in it.
fn remove_empty(path: &Path) -> io::Result<()> {
    match fs::remove_dir(path) {
        Err(err) if err.kind() == io::ErrorKind::DirectoryNotEmpty => Ok(()),
        removed => removed,
    }
}

/// Whether a file is at `path` itself, and not through a link.
fn is_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.is_file())
}

fn server_in(folder: &Path) -> PathBuf {
    folder.join(launcher::file_name(SERVER))
}

/// `archives` as [`MARK`] names them.
fn named(archives: &[Piece]) -> Vec<String> {
    let named = archives.iter();
    named
        .map(|archive| format!("{} {}", archive.sha256, archive.name))
        .collect()
}

pub fn not_unpacked(err: &io::Error) -> String {
    format!("llama.cpp could not be unpacked: {err}.")
}

/// What [`MARK`] says of an unpacked build.
#[derive(Debug, Default)]
struct Build {
    files: Vec<String>,
    archives: Vec<String>,
    whole: bool,
}

const FILE: &str = "file ";
const ARCHIVE: &str = "archive ";
const WHOLE: &str = "whole";

impl Build {
    /// `None` for a folder Floti did not unpack.
    fn read(place: &Path) -> Option<Self> {
        let mark = place.join(MARK);
        if links::is_link(place) || !is_file(&mark) {
            return None;
        }
        let said = fs::read_to_string(mark).ok()?;
        let mut lines = said.lines();
        if lines.next() != Some(MARK_SAYS) {
            return None;
        }
        let mut build = Self::default();
        for line in lines {
            if let Some(name) = line.strip_prefix(FILE) {
                build.files.push(name.to_owned());
            } else if let Some(archive) = line.strip_prefix(ARCHIVE) {
                build.archives.push(archive.to_owned());
            } else if line == WHOLE {
                build.whole = true;
            }
        }
        Some(build)
    }
}

/// A folder archives are unpacked into. Each file is in its list before it is
/// on the disk.
struct Unpacked {
    folder: PathBuf,
    list: File,
    names: HashSet<String>,
}

impl Unpacked {
    fn new(folder: &Path) -> io::Result<Self> {
        let mut list = File::create_new(folder.join(MARK))?;
        writeln!(list, "{MARK_SAYS}")?;
        Ok(Self {
            folder: folder.to_owned(),
            list,
            names: HashSet::new(),
        })
    }

    /// Where the file called `name` goes.
    fn add(&mut self, name: &str) -> io::Result<PathBuf> {
        if !self.names.insert(name.to_owned()) {
            return Err(io::Error::other("it holds two files of one name"));
        }
        writeln!(self.list, "{FILE}{name}")?;
        Ok(self.folder.join(name))
    }

    fn finish(mut self, archives: &[Piece]) -> io::Result<()> {
        for archive in named(archives) {
            writeln!(self.list, "{ARCHIVE}{archive}")?;
        }
        writeln!(self.list, "{WHOLE}")?;
        self.list.sync_all()
    }

    /// Unpacks `archive`, whose files are all in one folder. One that holds
    /// anything else is no build of the publisher's, and is refused.
    fn unpack(&mut self, archive: File, is_zip: bool, stop: &Stop) -> io::Result<()> {
        if is_zip {
            self.unzip(archive, stop)
        } else {
            self.untar(archive, stop)
        }
    }

    fn unzip(&mut self, archive: File, stop: &Stop) -> io::Result<()> {
        let mut archive = zip::ZipArchive::new(BufReader::new(archive))?;
        for at in 0..archive.len() {
            goes_on(stop)?;
            let mut entry = archive.by_index(at)?;
            let name = entry.name()?.into_owned();
            if !entry.is_file() || !is_plain(&name) {
                return Err(leads_out(&name));
            }
            let mut file = File::create_new(self.add(&name)?)?;
            io::copy(&mut entry, &mut file)?;
        }
        Ok(())
    }

    fn untar(&mut self, archive: File, stop: &Stop) -> io::Result<()> {
        let archive = flate2::read::GzDecoder::new(BufReader::new(archive));
        let mut archive = tar::Archive::new(archive);
        // The folder the publisher puts all of one in.
        let mut top: Option<String> = None;
        let mut others: Vec<(String, String)> = Vec::new();
        for entry in archive.entries()? {
            goes_on(stop)?;
            let mut entry = entry?;
            let path = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
            let kind = entry.header().entry_type();
            let path = path.strip_prefix("./").unwrap_or(&path);
            if kind.is_dir() && ["", "."].contains(&path) {
                continue;
            }
            let (folder, name) = match path.split_once('/') {
                Some((folder, name)) => (Some(folder), name),
                None if kind.is_dir() => (Some(path), ""),
                None => (None, path),
            };
            if let Some(folder) = folder {
                let top = top.get_or_insert_with(|| folder.to_owned());
                if top != folder || !is_plain(folder) {
                    return Err(leads_out(path));
                }
            }
            if kind.is_dir() && name.is_empty() {
                continue;
            }
            if !is_plain(name) {
                return Err(leads_out(path));
            }
            if kind.is_file() {
                entry.set_preserve_permissions(true);
                entry.unpack(self.add(name)?)?;
                continue;
            }
            // Only a library under a shorter name of its own.
            let to = entry.link_name_bytes().filter(|_| kind.is_symlink());
            let to = to.map(|to| String::from_utf8_lossy(&to).into_owned());
            match to.filter(|to| is_plain(to)) {
                Some(to) => others.push((name.to_owned(), to)),
                None => return Err(leads_out(path)),
            }
        }
        self.name_again(others)
    }

    /// Puts files there under other names too, each as a file: no link is ever
    /// made. A name can be another's of these.
    fn name_again(&mut self, mut others: Vec<(String, String)>) -> io::Result<()> {
        while !others.is_empty() {
            let (now, later): (Vec<_>, Vec<_>) = others
                .into_iter()
                .partition(|(_, of)| self.names.contains(of));
            if now.is_empty() {
                return Err(leads_out(&later[0].0));
            }
            for (name, of) in now {
                let (of, place) = (self.folder.join(of), self.add(&name)?);
                if fs::hard_link(&of, &place).is_err() {
                    fs::copy(&of, &place)?;
                }
            }
            others = later;
        }
        Ok(())
    }
}

fn goes_on(stop: &Stop) -> io::Result<()> {
    if stop.is_asked() {
        return Err(io::Error::other("it was stopped"));
    }
    Ok(())
}

fn leads_out(name: &str) -> io::Error {
    io::Error::other(format!("{name:?} in it is no plain file"))
}

/// Whether `name` is a file's alone, and may be one of an archive.
fn is_plain(name: &str) -> bool {
    let bad = |c: char| c.is_control() || "/\\:".contains(c);
    !["", ".", "..", MARK].contains(&name) && !name.contains(bad)
}

#[cfg(test)]
mod tests;
