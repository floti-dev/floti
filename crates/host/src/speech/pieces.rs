//! What voice typing downloads: an engine, a program for each kind of computer,
//! and the models' files, which are the same on all of them.
//!
//! Beside those this build names the ones the Floti before it downloaded
//! ([`SpeechFrom::earlier`]), which are used until the new are whole.

use url::Url;

pub use crate::downloads::Piece;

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
        match self {
            Self::Nowhere => None,
            Self::Published => published_here(ENGINES, MODEL),
            Self::Pieces(pieces) => Some(pieces.clone()),
        }
    }

    /// Those a Floti before this one downloaded, which work as well until the
    /// new ones are here. None where there were none.
    pub fn earlier(&self) -> Vec<Piece> {
        let earlier = match self {
            Self::Published => published_here(ENGINES_0_1, MODEL_0_1),
            Self::Nowhere | Self::Pieces(_) => None,
        };
        earlier.unwrap_or_default()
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

/// The speech engine at a version, for one kind of computer.
macro_rules! engine {
    ($version:literal, $os:literal, $arch:literal, $name:literal, $bytes:literal, $sha256:literal) => {
        Published {
            name: concat!("floti-speech-engine-", $version, "-", $name),
            target: Some(($os, $arch)),
            url: concat!(
                "https://github.com/floti-dev/floti/releases/download/speech-engine-v",
                $version,
                "/floti-speech-engine-",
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
        "0.2.0",
        "windows",
        "x86_64",
        "windows-x64.exe",
        22_418_432,
        "83c982266cb55c4be8ac1a11303ffc7b183d90100aa5e2149fc1314e454e7ddc"
    ),
    engine!(
        "0.2.0",
        "windows",
        "aarch64",
        "windows-arm64.exe",
        20_186_112,
        "24787afecdc6f75b0b2a5eebff072abacaf25725db00ca0828d307ed837e6572"
    ),
    engine!(
        "0.2.0",
        "macos",
        "aarch64",
        "macos-arm64",
        20_110_560,
        "026f07ed55099e96cc3fc18956113497b1acd39401a235e4e10ba0e8c68a6ca3"
    ),
    engine!(
        "0.2.0",
        "linux",
        "x86_64",
        "linux-x64",
        33_061_184,
        "9c2b8a9fbec14b9e065f7b8087192795175556ed093dffd54d73348465f24d7f"
    ),
    engine!(
        "0.2.0",
        "linux",
        "aarch64",
        "linux-arm64",
        25_780_240,
        "bc71a197daec92227b2ff8d7366b0126f2d53bdc0c98a1eb075f57efe460c6e5"
    ),
];

macro_rules! model {
    ($name:literal, $bytes:literal, $sha256:literal) => {
        Published {
            name: $name,
            target: None,
            url: concat!(
                "https://github.com/floti-dev/floti/releases/download/speech-model-v1/",
                $name
            ),
            bytes: $bytes,
            sha256: $sha256,
            program: false,
        }
    };
}

/// The models' files that engine reads, from a GitHub release of their own:
/// Parakeet Ultra, which hears, and Dettivo's tagger. Their licences ask that
/// `NOTICE` goes with them.
const MODEL: &[Published] = &[
    model!(
        "NOTICE",
        34_859,
        "8f7b72f8d12858895c208dd8c2f5ee1d31d9e298a9d549fad20ecf8bba10dfd7"
    ),
    model!(
        "cleanup_tagger.int8_compact.onnx",
        64_314_593,
        "4067a2da15feb7a711fb939a53bc2b6de41c8e7968d0d0c3434b69c12f37884b"
    ),
    model!(
        "decoder.int8.onnx",
        11_896_483,
        "054e45b8d45e5b2e69783aac9197cc138b126c21dfc9c9673669d5119c9cdd2e"
    ),
    model!(
        "encoder-0.int8.onnx",
        299_665,
        "7d1ea4b789e7451f438013d86a6a33c64442a1336bc2bd2cac4e5c1d1a09e8fa"
    ),
    model!(
        "encoder-0.int8.weights",
        205_910_016,
        "10c20f4e85e7f9a4446373324f89b249269c5b047ce0a547371727cf541888b5"
    ),
    model!(
        "encoder-1.int8.onnx",
        288_334,
        "1139cb87b4b2ab43ce4cff95e79f3f4edf1a7720a01fd3d6e99f2548b3b68438"
    ),
    model!(
        "encoder-1.int8.weights",
        202_637_312,
        "8771870952f7a1659540c9c3c9146c2ba9a189623b0970e6ea8affc0d406efb5"
    ),
    model!(
        "encoder-2.int8.onnx",
        289_294,
        "768679a038abcf7a9df948d50e5fe4de799912eb71637e06bd8901f22b708d68"
    ),
    model!(
        "encoder-2.int8.weights",
        202_637_312,
        "c46d1a619b8b2bd311c8ad62b8f35887c309240f272efcc95fef042e3a9cd40e"
    ),
    model!(
        "frontend.onnx",
        80_790,
        "a1fc0a53ba1915e5343a1cbe5264e41beba71fd63b1da9f7faed5042b76611a6"
    ),
    model!(
        "frontend.weights",
        4_771_840,
        "d4ef3e5a058c5e014412f0884b292754df78f82d2b1d0bf1fca82d43ce13a338"
    ),
    model!(
        "joiner.int8.onnx",
        9_589_201,
        "5255259ca4b7e6c1d728da6640fa189f523427d7729f0252be65074c6cde60c7"
    ),
    model!(
        "runtime_config.json",
        29_976,
        "889551df1f17124db0515b0be1a6c73fa6d6fc6cc174eb001764e5b8d18c3ac7"
    ),
    model!(
        "tokens.npz",
        2_414_906,
        "6517bbd5d46370694a6893ac42c0bc8733121610960a0c889912ddc3446d26ae"
    ),
    model!(
        "tokens.txt",
        93_939,
        "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d"
    ),
];

/// The engine that has no marks for the words of a text and lays no model out.
const ENGINES_0_1: &[Published] = &[
    engine!(
        "0.1.0",
        "windows",
        "x86_64",
        "windows-x64.exe",
        20_482_048,
        "bad70cadcca91d80005fdd4d70d38b2d7ceb2e5936cc6a389f4865a94eae09a2"
    ),
    engine!(
        "0.1.0",
        "windows",
        "aarch64",
        "windows-arm64.exe",
        20_290_560,
        "3083627a7c0e33e029af6ebc72f5e5e1e1332acc3055b7c569a6bbbcded484c5"
    ),
    engine!(
        "0.1.0",
        "macos",
        "aarch64",
        "macos-arm64",
        19_919_568,
        "f8680e6acd123dcfb6dfad8ab337be210e891aa46de91a9ce8019b957a7f5c1c"
    ),
    engine!(
        "0.1.0",
        "linux",
        "x86_64",
        "linux-x64",
        32_446_120,
        "d70f8558b8e2dab50db955f6f4e67edf58b6e31700c061c03601cedbc51ad4b2"
    ),
    engine!(
        "0.1.0",
        "linux",
        "aarch64",
        "linux-arm64",
        29_253_912,
        "d92aee11462c1dfca044d53f9bf26253dcb1d79af9e65b475f5164c3ffe3d2d9"
    ),
];

macro_rules! model_0_1 {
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
const MODEL_0_1: &[Published] = &[
    model_0_1!(
        "encoder.int8.onnx",
        653_312_901,
        "75746d7d8c3c386eb12e4a853f97bc821c577f2635aba078777ed3466c5dfd2f"
    ),
    model_0_1!(
        "decoder.int8.onnx",
        11_845_274,
        "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5"
    ),
    model_0_1!(
        "joiner.int8.onnx",
        6_355_277,
        "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98"
    ),
    model_0_1!(
        "tokens.txt",
        93_939,
        "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d"
    ),
];

fn published_here(engines: &[Published], model: &[Published]) -> Option<Vec<Piece>> {
    published(engines, model, std::env::consts::OS, std::env::consts::ARCH)
}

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

    /// What this build names, and what the one before it did.
    const SETS: [(&[Published], &[Published]); 2] = [(ENGINES, MODEL), (ENGINES_0_1, MODEL_0_1)];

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
        assert!(SpeechFrom::Nowhere.earlier().is_empty());
    }

    #[test]
    fn every_system_floti_has_gets_one_engine() {
        for (os, arch) in [
            ("windows", "x86_64"),
            ("windows", "aarch64"),
            ("macos", "aarch64"),
            ("linux", "x86_64"),
            ("linux", "aarch64"),
        ] {
            for (engines, model) in SETS {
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
        for (engines, model) in SETS {
            let mut named = BTreeSet::new();
            for piece in engines.iter().chain(model) {
                assert!(piece.url.starts_with("https://"), "{}", piece.name);
                assert_eq!(piece.sha256.len(), 64, "{}", piece.name);
                let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
                assert!(piece.sha256.chars().all(hex), "{}", piece.name);
                assert!(!piece.name.contains(['/', '\\']), "{}", piece.name);
                assert!(named.insert((piece.name, piece.target)), "{}", piece.name);
            }
        }
        let speech = published(ENGINES, MODEL, "linux", "x86_64").unwrap();
        assert_eq!(
            speech[0].url.as_str(),
            "https://github.com/floti-dev/floti/releases/download/speech-engine-v0.2.0/floti-speech-engine-0.2.0-linux-x64"
        );
        let size = |model: &[Published]| model.iter().map(|piece| piece.bytes).sum::<u64>();
        assert_eq!(size(MODEL_0_1), 671_607_391);
        assert_eq!(size(MODEL), 705_288_520);
    }
}
