//! What NVIDIA's `nvidia-smi` says: which CUDA version the driver takes, and
//! each card's memory. It comes with the driver, and nothing else says either
//! without loading NVIDIA's libraries into the host, which a fault in them
//! would take down.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use crate::platform::launcher::{Native as Launch, ProgramLauncher};

/// How long one run is waited for. A card that is asleep takes some seconds.
const LIMIT: Duration = Duration::from_secs(15);

/// The most of its output that is read.
const MOST: u64 = 256 * 1024;

const QUERY: [&str; 2] = [
    // The name is last, as it alone may hold a comma.
    "--query-gpu=pci.bus_id,pci.device_id,memory.total,memory.free,name",
    "--format=csv,noheader,nounits",
];

/// What it says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told {
    /// The newest CUDA version the driver takes, as major and minor.
    pub cuda: Option<(u32, u32)>,
    pub gpus: Vec<Gpu>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gpu {
    pub name: String,
    /// The PCI address, as `0000:07:00.0`.
    pub address: Option<String>,
    /// The PCI device number.
    pub device: Option<u32>,
    pub memory: Option<u64>,
    pub free: Option<u64>,
}

/// Asks the first of `places` that is there. `None` when none is, or it does
/// not answer in time.
pub fn ask(places: &[PathBuf]) -> Option<Told> {
    let program = places.iter().find(|place| place.is_file())?;
    let gpus = gpus(&run(program, &QUERY, LIMIT)?);
    // The version is only in what it prints for a person.
    let cuda = run(program, &[], LIMIT).as_deref().and_then(cuda_version);
    Some(Told { cuda, gpus })
}

/// What `program` prints, when it ends well within `limit`.
pub fn run(program: &Path, args: &[&str], limit: Duration) -> Option<String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    Launch.windowless(&mut command);
    let mut child = command.spawn().ok()?;
    let output = child.stdout.take()?;
    let (said, heard) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let read = output.take(MOST).read_to_end(&mut text);
        let _ = said.send(read.map(|_| text));
    });
    let text = heard.recv_timeout(limit);
    if text.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().ok()?;
    let text = text.ok()?.ok()?;
    status
        .success()
        .then(|| String::from_utf8_lossy(&text).into_owned())
}

/// The version after `CUDA Version:`, which newer drivers call
/// `CUDA UMD Version:`.
pub fn cuda_version(said: &str) -> Option<(u32, u32)> {
    let after = ["CUDA Version:", "CUDA UMD Version:"]
        .iter()
        .find_map(|label| said.split_once(label).map(|(_, after)| after))?;
    let (major, minor) = after.split_whitespace().next()?.split_once('.')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// The cards in what [`QUERY`] prints.
pub fn gpus(said: &str) -> Vec<Gpu> {
    said.lines().filter_map(gpu).collect()
}

fn gpu(line: &str) -> Option<Gpu> {
    let mut fields = line.splitn(5, ',').map(str::trim);
    let address = fields.next()?;
    let device = fields.next()?;
    let memory = fields.next()?;
    let free = fields.next()?;
    let name = fields.next()?;
    let mebibytes = |text: &str| text.parse::<u64>().ok().map(|n| n * 1024 * 1024);
    Some(Gpu {
        name: name.into(),
        address: pci_address(address),
        // The device number above the vendor's, as `0x220810DE`.
        device: device
            .strip_prefix("0x")
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .map(|both| both >> 16),
        memory: mebibytes(memory),
        free: mebibytes(free),
    })
}

/// `00000000:07:00.0` as the OS writes it, with a domain of four digits.
fn pci_address(text: &str) -> Option<String> {
    let (domain, rest) = text.split_once(':')?;
    let domain = u32::from_str_radix(domain, 16).ok()?;
    Some(format!("{domain:04x}:{}", rest.to_ascii_lowercase()))
}
