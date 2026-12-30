//! What voice typing downloads: the engine, a program for each kind of
//! computer, and the model's files, which are the same on all of them.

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
    /// The pieces this computer needs, or `None` where voice typing does not
    /// run on it.
    pub fn pieces(&self) -> Option<Vec<Piece>> {
        match self {
            Self::Nowhere => None,
            Self::Published => published(ENGINES, std::env::consts::OS, std::env::consts::ARCH),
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

macro_rules! engine {
    ($os:literal, $arch:literal, $name:literal, $bytes:literal, $sha256:literal) => {
        Published {
            name: concat!("floti-speech-engine-0.1.0-", $name),
            target: Some(($os, $arch)),
            url: concat!(
                "https://github.com/floti-dev/floti/releases/download/speech-engine-v0.1.0/",
                "floti-speech-engine-0.1.0-",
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
        "windows",
        "x86_64",
        "windows-x64.exe",
        20_482_048,
        "bad70cadcca91d80005fdd4d70d38b2d7ceb2e5936cc6a389f4865a94eae09a2"
    ),
    engine!(
        "windows",
        "aarch64",
        "windows-arm64.exe",
        20_290_560,
        "3083627a7c0e33e029af6ebc72f5e5e1e1332acc3055b7c569a6bbbcded484c5"
    ),
    engine!(
        "macos",
        "aarch64",
        "macos-arm64",
        19_919_568,
        "f8680e6acd123dcfb6dfad8ab337be210e891aa46de91a9ce8019b957a7f5c1c"
    ),
    engine!(
        "linux",
        "x86_64",
        "linux-x64",
        32_446_120,
        "d70f8558b8e2dab50db955f6f4e67edf58b6e31700c061c03601cedbc51ad4b2"
    ),
    engine!(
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

fn published(engines: &[Published], os: &str, arch: &str) -> Option<Vec<Piece>> {
    let pieces: Vec<Piece> = engines
        .iter()
        .chain(MODEL)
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
        let pieces = published(&[ENGINE], "windows", "x86_64").unwrap();
        assert_eq!(pieces[0].name, "engine.exe");
        assert_eq!(pieces.len(), 1 + MODEL.len());
    }

    #[test]
    fn a_computer_with_no_engine_downloads_no_model() {
        assert!(published(&[ENGINE], "windows", "aarch64").is_none());
        assert!(SpeechFrom::Nowhere.pieces().is_none());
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
            let pieces = published(ENGINES, os, arch).unwrap();
            let programs: Vec<_> = pieces.iter().filter(|piece| piece.program).collect();
            assert_eq!(programs.len(), 1, "{os} {arch}");
            assert_eq!(programs[0].name.ends_with(".exe"), os == "windows");
        }
        assert!(published(ENGINES, "macos", "x86_64").is_none());
    }

    #[test]
    fn every_published_piece_is_whole() {
        let mut named = BTreeSet::new();
        for piece in ENGINES.iter().chain(MODEL) {
            assert!(piece.url.starts_with("https://"), "{}", piece.name);
            assert_eq!(piece.sha256.len(), 64, "{}", piece.name);
            let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
            assert!(piece.sha256.chars().all(hex), "{}", piece.name);
            assert!(!piece.name.contains(['/', '\\']), "{}", piece.name);
            assert!(named.insert((piece.name, piece.target)), "{}", piece.name);
        }
        let model: u64 = MODEL.iter().map(|piece| piece.bytes).sum();
        assert_eq!(model, 671_607_391);
    }
}
