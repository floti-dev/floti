//! What voice typing and the cleanup download, each for itself: an engine, a
//! program for each kind of computer, and the model's files, which are the same
//! on all of them.

use url::Url;

/// One file to download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// What it is called on the disk, beside the others.
    pub name: String,
    pub url: Url,
    pub bytes: u64,
    /// Its SHA-256, in lowercase hex.
    pub sha256: String,
    /// Whether it is the engine, which the host runs.
    pub program: bool,
}

/// Where a host's voice typing comes from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SpeechFrom {
    /// This host has none: what a test's host has unless it brings a fake.
    #[default]
    Nowhere,
    /// What this build of Floti names.
    Published,
    /// These.
    Pieces(Vec<Piece>),
}

impl SpeechFrom {
    /// The pieces voice typing needs on this computer, or `None` where it does
    /// not run on it.
    pub fn pieces(&self) -> Option<Vec<Piece>> {
        self.of(ENGINES, MODEL)
    }

    /// The same for the cleanup.
    pub fn cleanup_pieces(&self) -> Option<Vec<Piece>> {
        self.of(CLEANUP_ENGINES, CLEANUP_MODEL)
    }

    /// How much memory a computer needs in all for the cleanup's pieces.
    /// Those a test brings are small and need none.
    pub fn cleanup_memory_needed(&self) -> u64 {
        match self {
            Self::Published => CLEANUP_NEEDS,
            Self::Nowhere | Self::Pieces(_) => 0,
        }
    }

    fn of(&self, engines: &[Published], model: &[Published]) -> Option<Vec<Piece>> {
        let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
        match self {
            Self::Nowhere => None,
            Self::Published => published(engines, model, os, arch),
            Self::Pieces(pieces) => Some(pieces.clone()),
        }
    }
}

/// A piece as this build names it.
struct Published {
    name: &'static str,
    /// The kind of computer it is for, by its OS and processor as Rust names
    /// them, or `None` for all.
    target: Option<(&'static str, &'static str)>,
    url: &'static str,
    bytes: u64,
    sha256: &'static str,
    program: bool,
}

/// An engine at a version, for one kind of computer.
macro_rules! engine {
    ($engine:literal, $version:literal, $os:literal, $arch:literal, $name:literal, $bytes:literal, $sha256:literal) => {
        Published {
            name: concat!("floti-", $engine, "-", $version, "-", $name),
            target: Some(($os, $arch)),
            url: concat!(
                "https://github.com/floti-dev/floti/releases/download/",
                $engine,
                "-v",
                $version,
                "/floti-",
                $engine,
                "-",
                $version,
                "-",
                $name
            ),
            bytes: $bytes,
            sha256: $sha256,
            program: true,
        }
    };
}

/// The engine for each kind of computer it is built for, from a GitHub release
/// of its own (`.github/workflows/speech-engine.yml`), whose `SHA256SUMS` has
/// these hashes. A computer with none here has no voice typing, and nothing is
/// downloaded to it.
const ENGINES: &[Published] = &[
    engine!(
        "speech-engine",
        "0.1.0",
        "windows",
        "x86_64",
        "windows-x64.exe",
        20_482_048,
        "bad70cadcca91d80005fdd4d70d38b2d7ceb2e5936cc6a389f4865a94eae09a2"
    ),
    engine!(
        "speech-engine",
        "0.1.0",
        "windows",
        "aarch64",
        "windows-arm64.exe",
        20_290_560,
        "3083627a7c0e33e029af6ebc72f5e5e1e1332acc3055b7c569a6bbbcded484c5"
    ),
    engine!(
        "speech-engine",
        "0.1.0",
        "macos",
        "aarch64",
        "macos-arm64",
        19_919_568,
        "f8680e6acd123dcfb6dfad8ab337be210e891aa46de91a9ce8019b957a7f5c1c"
    ),
    engine!(
        "speech-engine",
        "0.1.0",
        "linux",
        "x86_64",
        "linux-x64",
        32_446_120,
        "d70f8558b8e2dab50db955f6f4e67edf58b6e31700c061c03601cedbc51ad4b2"
    ),
    engine!(
        "speech-engine",
        "0.1.0",
        "linux",
        "aarch64",
        "linux-arm64",
        29_253_912,
        "d92aee11462c1dfca044d53f9bf26253dcb1d79af9e65b475f5164c3ffe3d2d9"
    ),
];

macro_rules! model {
    ($name:literal, $bytes:literal, $sha256:literal) => {
        Published {
            name: $name,
            target: None,
            url: concat!(
                "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8",
                "/resolve/1b9656b62082e659d631466eedad15e7fa75b2e0/",
                $name
            ),
            bytes: $bytes,
            sha256: $sha256,
            program: false,
        }
    };
}

/// Parakeet TDT 0.6B v3 by NVIDIA, under CC-BY-4.0, as int8 ONNX files. The
/// revision is pinned, so the files behind an address never change.
/// `third-party/parakeet.txt` is the credit its licence asks for.
const MODEL: &[Published] = &[
    model!(
        "encoder.int8.onnx",
        653_312_901,
        "75746d7d8c3c386eb12e4a853f97bc821c577f2635aba078777ed3466c5dfd2f"
    ),
    model!(
        "decoder.int8.onnx",
        11_845_274,
        "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5"
    ),
    model!(
        "joiner.int8.onnx",
        6_355_277,
        "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98"
    ),
    model!(
        "tokens.txt",
        93_939,
        "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d"
    ),
];

/// The program that runs the language model, for each kind of computer it is
/// built for, as [`ENGINES`] are (`.github/workflows/cleanup-engine.yml`). A
/// computer with none here has no cleanup.
const CLEANUP_ENGINES: &[Published] = &[
    engine!(
        "cleanup-engine",
        "0.1.0",
        "windows",
        "x86_64",
        "windows-x64.exe",
        4_842_496,
        "db838b4ddef47031817df37e8d21ccf08558694c503bbb8f4176aa7341164a92"
    ),
    engine!(
        "cleanup-engine",
        "0.1.0",
        "windows",
        "aarch64",
        "windows-arm64.exe",
        4_477_952,
        "c5b730ca87fab68ea66794aaf46dc17e15034c8ecbc5b3f01e76e635a21d265f"
    ),
    engine!(
        "cleanup-engine",
        "0.1.0",
        "macos",
        "aarch64",
        "macos-arm64",
        4_073_104,
        "08c2ca6c50d92ec308fa9ef0bb6b1fa8678c499fc2cd962a54528df3df945d91"
    ),
    engine!(
        "cleanup-engine",
        "0.1.0",
        "linux",
        "x86_64",
        "linux-x64",
        6_116_096,
        "aa14cc297740b1be8dca0cb584c6fbfde6ef739e8932b9fd3fc80e3f774e9dff"
    ),
    engine!(
        "cleanup-engine",
        "0.1.0",
        "linux",
        "aarch64",
        "linux-arm64",
        5_042_944,
        "aa25266316e47c377dbb7ea2faa6da07e918aac88e8b9a3e148fa7176a0f52d6"
    ),
];

/// With less memory in all than this a computer has no room for the model
/// beside what else runs. One sold with 8 GB is under it, one with 16 GB over.
const CLEANUP_NEEDS: u64 = 10_000_000_000;

/// Gemma 4 E2B by Google, Apache-2.0, as llama.cpp's authors publish it.
const CLEANUP_MODEL: &[Published] = &[Published {
    name: "gemma-4-E2B-it-Q4_0.gguf",
    target: None,
    url: concat!(
        "https://huggingface.co/ggml-org/gemma-4-E2B-it-GGUF",
        "/resolve/2a8538c2e2d4687953a86c422c7c623cfd022880/",
        "gemma-4-E2B-it-Q4_0.gguf"
    ),
    bytes: 2_841_481_184,
    sha256: "8e30dff3ac4c8434c49a7036fa15564bdbb6044e42bf04550bf1a096ad7e6a52",
    program: false,
}];

fn published(
    engines: &[Published],
    model: &[Published],
    os: &str,
    arch: &str,
) -> Option<Vec<Piece>> {
    let pieces: Vec<Piece> = engines
        .iter()
        .chain(model)
        .filter(|piece| piece.target.is_none_or(|target| target == (os, arch)))
        .map(|piece| Piece {
            name: piece.name.to_owned(),
            url: Url::parse(piece.url).expect("a piece's address"),
            bytes: piece.bytes,
            sha256: piece.sha256.to_owned(),
            program: piece.program,
        })
        .collect();
    let runs = pieces.iter().any(|piece| piece.program);
    runs.then_some(pieces)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    const ENGINE: Published = Published {
        name: "engine.exe",
        target: Some(("windows", "x86_64")),
        url: "https://example.com/engine.exe",
        bytes: 5,
        sha256: "aa",
        program: true,
    };

    #[test]
    fn a_computer_gets_its_own_engine_and_the_model() {
        let pieces = published(&[ENGINE], MODEL, "windows", "x86_64").unwrap();
        assert_eq!(pieces[0].name, "engine.exe");
        assert_eq!(pieces.len(), 1 + MODEL.len());
    }

    #[test]
    fn a_computer_with_no_engine_downloads_no_model() {
        assert!(published(&[ENGINE], MODEL, "windows", "aarch64").is_none());
        assert!(SpeechFrom::Nowhere.pieces().is_none());
    }

    #[test]
    fn every_system_floti_has_gets_one_engine_of_each_kind() {
        for (os, arch) in [
            ("windows", "x86_64"),
            ("windows", "aarch64"),
            ("macos", "aarch64"),
            ("linux", "x86_64"),
            ("linux", "aarch64"),
        ] {
            for (engines, model) in [(ENGINES, MODEL), (CLEANUP_ENGINES, CLEANUP_MODEL)] {
                let pieces = published(engines, model, os, arch).unwrap();
                let programs: Vec<_> = pieces.iter().filter(|piece| piece.program).collect();
                assert_eq!(programs.len(), 1, "{os} {arch}");
                assert_eq!(programs[0].name.ends_with(".exe"), os == "windows");
            }
        }
        assert!(published(ENGINES, MODEL, "macos", "x86_64").is_none());
    }

    #[test]
    fn every_published_piece_is_whole() {
        let mut named = BTreeSet::new();
        for piece in [ENGINES, MODEL, CLEANUP_ENGINES, CLEANUP_MODEL]
            .into_iter()
            .flatten()
        {
            assert!(piece.url.starts_with("https://"), "{}", piece.name);
            assert_eq!(piece.sha256.len(), 64, "{}", piece.name);
            let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
            assert!(piece.sha256.chars().all(hex), "{}", piece.name);
            assert!(!piece.name.contains(['/', '\\']), "{}", piece.name);
            assert!(named.insert((piece.name, piece.target)), "{}", piece.name);
        }
        let speech = published(ENGINES, MODEL, "linux", "x86_64").unwrap();
        assert_eq!(
            speech[0].url.as_str(),
            "https://github.com/floti-dev/floti/releases/download/speech-engine-v0.1.0/floti-speech-engine-0.1.0-linux-x64"
        );
        let model: u64 = MODEL.iter().map(|piece| piece.bytes).sum();
        assert_eq!(model, 671_607_391);
    }
}
