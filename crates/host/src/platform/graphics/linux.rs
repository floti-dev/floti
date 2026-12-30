//! The cards on Linux: the kernel's adapters under `/sys/class/drm`, the names
//! `pci.ids` gives them, and the Vulkan drivers installed. It reads files
//! only, under a root it is given, so it is compiled and tested on every OS.

use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::{AMD, Adapter, Card, Graphics, INTEL, NVIDIA, cards_from, nvidia};

/// The Linux implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Graphics for Native {
    fn cards(&self) -> Option<Vec<Card>> {
        cards_from(adapters(Path::new("/")), || nvidia::ask(&nvidia_places()))
    }
}

/// Where the driver's `nvidia-smi` is, the last under Windows' Linux subsystem.
fn nvidia_places() -> Vec<PathBuf> {
    [
        "/usr/bin",
        "/usr/local/bin",
        "/run/current-system/sw/bin",
        "/usr/lib/wsl/lib",
    ]
    .iter()
    .map(|folder| Path::new(folder).join("nvidia-smi"))
    .collect()
}

/// Drivers of the graphics that are part of an ARM chip, which are on no PCI
/// bus.
const CHIP_DRIVERS: [&str; 6] = ["asahi", "etnaviv", "lima", "msm", "panfrost", "panthor"];

fn read(path: PathBuf) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.trim().to_owned())
}

fn number(path: PathBuf) -> Option<u64> {
    read(path)?.parse().ok()
}

fn pci_number(path: PathBuf) -> Option<u32> {
    u32::from_str_radix(read(path)?.strip_prefix("0x")?, 16).ok()
}

/// What `uevent` gives under `name`.
fn event<'a>(uevent: &'a str, name: &str) -> Option<&'a str> {
    uevent
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
}

/// The adapters under `root`, or `None` when the kernel's list of them could
/// not be read.
pub fn adapters(root: &Path) -> Option<Vec<Adapter>> {
    let classes = root.join("sys/class");
    let entries = match std::fs::read_dir(classes.join("drm")) {
        Ok(entries) => entries,
        // No graphics driver is loaded at all.
        Err(err) if err.kind() == ErrorKind::NotFound && classes.is_dir() => {
            return Some(Vec::new());
        }
        Err(_) => return None,
    };
    let mut cards: Vec<(u32, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            // `card0-HDMI-A-1` is one of a card's outputs.
            let index = name.strip_prefix("card")?.parse().ok()?;
            Some((index, entry.path().join("device")))
        })
        .collect();
    cards.sort();
    let names = ["usr/share/hwdata/pci.ids", "usr/share/misc/pci.ids"]
        .iter()
        .find_map(|path| std::fs::read_to_string(root.join(path)).ok());
    let vulkan = Vulkan::look(root);
    Some(
        cards
            .into_iter()
            .filter_map(|(_, device)| adapter(&device, names.as_deref(), &vulkan))
            .collect(),
    )
}

fn adapter(device: &Path, names: Option<&str>, vulkan: &Vulkan) -> Option<Adapter> {
    let uevent = read(device.join("uevent")).unwrap_or_default();
    let driver = event(&uevent, "DRIVER").unwrap_or_default();
    let Some(vendor) = pci_number(device.join("vendor")) else {
        // A part of the chip. Anything else with no vendor draws to a screen
        // and no more.
        return CHIP_DRIVERS.contains(&driver).then(|| Adapter {
            name: format!("Graphics of the processor ({driver})"),
            shares_memory: Some(true),
            vulkan: vulkan.of(0),
            metal: Some(false),
            ..Adapter::default()
        });
    };
    let id = pci_number(device.join("device")).unwrap_or_default();
    let address = event(&uevent, "PCI_SLOT_NAME").map(str::to_ascii_lowercase);
    let shares_memory = match vendor {
        // The kernel's amdgpu gives the Northbridge voltage, `in1`, for an
        // APU alone.
        AMD => has_hwmon_file(device, "in1_input"),
        // Intel's own graphics is always at this address, its cards never.
        INTEL => address.as_ref().map(|at| at == "0000:00:02.0"),
        NVIDIA => Some(false),
        _ => None,
    };
    let memory = number(device.join("mem_info_vram_total"));
    let used = number(device.join("mem_info_vram_used"));
    let free = match (memory, used, shares_memory) {
        (Some(total), Some(used), Some(false)) => Some(total.saturating_sub(used)),
        _ => None,
    };
    let name = read(device.join("product_name"))
        .filter(|name| !name.is_empty())
        .or_else(|| pci_name(names?, vendor, id))
        // NVIDIA's program names its own.
        .or_else(|| (vendor != NVIDIA).then(|| format!("Graphics ({vendor:04x}:{id:04x})")))
        .unwrap_or_default();
    Some(Adapter {
        name,
        vendor,
        device: id,
        address,
        software: false,
        memory,
        shares_memory,
        free,
        vulkan: vulkan.of(vendor),
        metal: Some(false),
        no_cuda: driver == "nouveau",
    })
}

/// Whether one of the device's sensor folders has `file`, or `None` when it
/// has no sensor folder to look in.
fn has_hwmon_file(device: &Path, file: &str) -> Option<bool> {
    let folders: Vec<_> = std::fs::read_dir(device.join("hwmon"))
        .ok()?
        .flatten()
        .collect();
    (!folders.is_empty()).then(|| folders.iter().any(|f| f.path().join(file).exists()))
}

/// The name `pci.ids` gives a device: a vendor's line starts with its number,
/// and each of its devices' with one tab.
fn pci_name(ids: &str, vendor: u32, device: u32) -> Option<String> {
    let vendor = format!("{vendor:04x} ");
    let device = format!("\t{device:04x} ");
    ids.lines()
        .skip_while(|line| !line.starts_with(&vendor))
        .skip(1)
        .take_while(|line| line.starts_with(['\t', '#']) || line.is_empty())
        .find_map(|line| line.strip_prefix(&device))
        .map(|name| name.trim().to_owned())
}

/// What Vulkan needs: the loader, and a driver's manifest.
struct Vulkan {
    loader: bool,
    manifests: HashSet<String>,
}

impl Vulkan {
    fn look(root: &Path) -> Self {
        let loader = [
            "usr/lib/x86_64-linux-gnu",
            "usr/lib/aarch64-linux-gnu",
            "usr/lib64",
            "usr/lib",
        ]
        .iter()
        .any(|folder| root.join(folder).join("libvulkan.so.1").exists());
        let manifests = [
            "etc/vulkan/icd.d",
            "etc/xdg/vulkan/icd.d",
            "usr/local/etc/vulkan/icd.d",
            "usr/local/share/vulkan/icd.d",
            "usr/share/vulkan/icd.d",
        ]
        .iter()
        .filter_map(|folder| std::fs::read_dir(root.join(folder)).ok())
        .flat_map(|entries| entries.flatten())
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.ends_with(".json"))
        // Draws on the processor.
        .filter(|name| !name.starts_with("lvp_"))
        .collect();
        Self { loader, manifests }
    }

    /// Whether there is Vulkan for a card of `vendor`. A driver with no loader
    /// where loaders usually are may have one elsewhere, so that is unknown.
    fn of(&self, vendor: u32) -> Option<bool> {
        let starts: &[&str] = match vendor {
            NVIDIA => &["nvidia", "nouveau"],
            AMD => &["radeon", "amd"],
            INTEL => &["intel"],
            _ => &["asahi", "freedreno", "panfrost", "broadcom"],
        };
        let driver = self
            .manifests
            .iter()
            .any(|name| starts.iter().any(|start| name.starts_with(start)));
        match (driver, self.loader) {
            (false, _) => Some(false),
            (true, true) => Some(true),
            (true, false) => None,
        }
    }
}
