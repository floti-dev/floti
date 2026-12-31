//! llama.cpp's server: the user's own on their `PATH` where it is new enough,
//! or the publisher's build for this computer's card, downloaded when a user
//! asks for it.
//!
//! The builds are named here, each file by its size and SHA-256, and nothing
//! else is ever downloaded. They come as archives, which are unpacked into a
//! folder of this build's own beside them and then deleted. That folder is
//! whole when [`MARK`] is in it, which is written last, and nothing is deleted
//! that has none.

use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use floti_protocol::channels::workspace::{
    HostSettings, LOCAL_MODEL_CARD_AUTOMATIC, LOCAL_MODEL_CARD_NONE,
};
use url::Url;

use super::computer::{self, Hardware};
use crate::agent::ask;
use crate::downloads::{Ended, Files, Means, Piece};
use crate::platform::graphics::{Card, Cuda};
use crate::platform::launcher::{self, FileIdentity, ProgramLauncher};
use crate::platform::{held_files, links};
use crate::update::network::Stop;

/// The publisher's build Floti downloads, and the oldest of a user's own that
/// does all that is asked of it.
const BUILD: u32 = 13368;
const VERSION: &str = "1.2.0";

/// The major version of CUDA its builds are for.
const CUDA: u32 = 13;

/// The program's name on a `PATH`, and in an archive without its ending.
const SERVER: &str = "llama-server";

/// The file that says an unpacked build is whole.
const MARK: &str = "floti-build.txt";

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
}

/// What the program of a user's own said last, for the file it was then.
#[derive(Debug, Default)]
pub struct Asked(Mutex<Option<(PathBuf, FileIdentity, Option<Own>)>>);

impl ProgramFrom {
    /// The user's own, where it is new enough. It can take long: the program
    /// is run to be asked.
    pub fn own(&self, asked: &Asked) -> Option<Own> {
        let path = match self {
            Self::Nowhere => return None,
            Self::Published => launcher::Native.find(SERVER.as_ref())?,
            Self::Given { own, .. } => own.clone()?,
        };
        let identity = FileIdentity::of(&path);
        let mut asked = asked.0.lock().unwrap_or_else(|held| held.into_inner());
        if let Some((known, is, own)) = &*asked
            && (known, Some(is)) == (&path, identity.as_ref())
        {
            return own.clone();
        }
        let own = version(&path)
            .filter(|version| build_of(version).is_some_and(|build| build >= BUILD))
            .map(|version| Own {
                path: path.clone(),
                version,
            });
        if let Some(identity) = identity {
            *asked = Some((path, identity, own.clone()));
        }
        own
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

/// A downloaded llama.cpp, in the folder the user chose or Floti's own.
#[derive(Debug, Clone)]
pub struct Downloaded {
    files: Files,
    folder: PathBuf,
}

impl Downloaded {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            files: Files::new(folder.clone(), "llama.cpp"),
            folder,
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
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
        let place = self.place(archives)?;
        let mark = fs::read_to_string(place.join(MARK)).ok()?;
        let server = server_in(&place);
        (mark == marked(archives) && server.is_file()).then_some(server)
    }

    /// Whether the build for CUDA may do here: it was not tried, or it found
    /// the card.
    pub fn may_use_cuda(&self) -> bool {
        !self.folder.join(NO_CUDA).is_file()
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
            fs::write(self.folder.join(NO_CUDA), "")?;
        }
        Ok(finds)
    }

    /// The version that is downloaded.
    pub fn version() -> &'static str {
        VERSION
    }

    /// How much of `archives` is here.
    pub fn here(&self, archives: &[Piece]) -> u64 {
        self.files.here(archives)
    }

    /// Downloads and unpacks `archives`.
    pub fn complete(&self, archives: &[Piece], means: &mut Means<'_>) -> Result<(), Ended> {
        let unpacked = |err: io::Error| Ended::Failed(not_unpacked(&err));
        let place = self
            .place(archives)
            .ok_or_else(|| unpacked(io::Error::other("it is of no kind Floti knows")))?;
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
        // Marked at once as Floti's to delete, and as not whole.
        fs::write(new.join(MARK), "").map_err(unpacked)?;
        for archive in archives {
            unpack(&self.folder.join(&archive.name), &new, means.stop).map_err(|err| {
                if means.stop.is_asked() {
                    Ended::Stopped
                } else {
                    unpacked(err)
                }
            })?;
        }
        let server = server_in(&new);
        if !server.is_file() {
            return Err(unpacked(io::Error::other("it has no llama-server")));
        }
        means.disk.let_run(&server).map_err(unpacked)?;
        fs::write(new.join(MARK), marked(archives)).map_err(unpacked)?;
        self.clear(&place).map_err(unpacked)?;
        fs::rename(&new, &place).map_err(unpacked)?;
        // What they held is in place.
        self.files.remove(archives).map_err(unpacked)
    }

    /// Deletes every build that was unpacked here, and what was downloaded.
    pub fn remove(&self, archives: &[Piece]) -> io::Result<()> {
        self.files.remove(archives)?;
        match fs::remove_file(self.folder.join(NO_CUDA)) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
            _ => {}
        }
        for build in self.builds() {
            self.clear(&build)?;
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
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        entries
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("llama-b"))
            .map(|entry| entry.path())
            .filter(|path| !links::is_link(path) && path.join(MARK).is_file())
            .collect()
    }

    /// Deletes the folder at `path`, which has to be one of Floti's.
    pub fn clear(&self, path: &Path) -> io::Result<()> {
        if links::is_link(path) {
            return Err(io::Error::other("a link is in its place"));
        }
        if !path.exists() {
            return Ok(());
        }
        if !path.join(MARK).is_file() {
            return Err(io::Error::other("another folder is in its place"));
        }
        held_files::remove_tree(&links::Native, path).map_err(io::Error::other)
    }
}

fn server_in(folder: &Path) -> PathBuf {
    folder.join(format!("{SERVER}{}", std::env::consts::EXE_SUFFIX))
}

/// What [`MARK`] says of a build unpacked from `archives`.
fn marked(archives: &[Piece]) -> String {
    archives
        .iter()
        .map(|archive| format!("{} {}\n", archive.sha256, archive.name))
        .collect()
}

pub fn not_unpacked(err: &io::Error) -> String {
    format!("llama.cpp could not be unpacked: {err}.")
}

/// Unpacks `archive` into `folder`, every file by its name alone: the builds
/// have all of theirs in one folder, and so nothing can lead out of it.
fn unpack(archive: &Path, folder: &Path, stop: &Stop) -> io::Result<()> {
    let file = BufReader::new(File::open(archive)?);
    let stopped = || {
        if stop.is_asked() {
            Err(io::Error::other("it was stopped"))
        } else {
            Ok(())
        }
    };
    if archive.extension().is_some_and(|ending| ending == "zip") {
        let mut archive = zip::ZipArchive::new(file)?;
        for at in 0..archive.len() {
            stopped()?;
            let mut entry = archive.by_index(at)?;
            if entry.is_file()
                && let Some(name) = plain_name(Path::new(&*entry.name()?))
            {
                io::copy(&mut entry, &mut File::create(folder.join(name))?)?;
            }
        }
        return Ok(());
    }
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(file));
    for entry in archive.entries()? {
        stopped()?;
        let mut entry = entry?;
        let Some(name) = plain_name(&entry.path()?) else {
            continue;
        };
        let place = folder.join(name);
        match entry.header().entry_type() {
            tar::EntryType::Regular => {
                entry.set_preserve_permissions(true);
                entry.unpack(&place)?;
            }
            // A library under its shorter names. One that leads elsewhere is
            // none of these.
            tar::EntryType::Symlink => {
                let to = entry.link_name()?;
                if let Some(to) = to.as_deref().filter(|to| to.components().count() == 1)
                    && plain_name(to).is_some()
                {
                    entry.unpack(&place)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The last part of `path`, where it is a file name.
fn plain_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    (name != MARK && !name.contains(['/', '\\', ':'])).then(|| name.to_owned())
}

#[cfg(test)]
mod tests;
