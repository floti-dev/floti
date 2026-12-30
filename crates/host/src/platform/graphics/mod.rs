//! The graphics cards of this computer, and what each can run.
//!
//! Nothing calls this yet but its tests.
//!
//! Each OS says what adapters it has ([`Adapter`]), and on Windows and Linux
//! NVIDIA's `nvidia-smi` adds what only it says of an NVIDIA card. What of
//! that is a card is worked out here, the same on every OS. Nothing is decided
//! about which build of a program to run or what fits a card.

#[cfg(test)]
mod tests;

pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
pub mod nvidia;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::Native;
#[cfg(target_os = "macos")]
pub use macos::Native;
#[cfg(target_os = "windows")]
pub use windows::Native;

/// The OS's side of it.
pub trait Graphics: Send + Sync {
    /// The graphics cards, an empty list when the computer has none, or
    /// `None` when they could not be looked for. Software, virtual and
    /// remote-desktop adapters are not cards. It can take seconds, so it is
    /// not for a thread that must not wait.
    fn cards(&self) -> Option<Vec<Card>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Maker {
    Nvidia,
    Amd,
    Intel,
    Apple,
    Other,
}

/// Whether CUDA can run on a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cuda {
    No,
    /// The newest CUDA version the card's driver takes.
    Runs {
        major: u32,
        minor: u32,
    },
    Unknown,
}

/// One graphics card. What could not be told of it is `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    pub maker: Maker,
    /// The memory that is the card's own, in bytes: all of a card's, the part
    /// set aside for a processor's graphics, and for an Apple processor the
    /// most macOS says the graphics may use.
    pub memory: Option<u64>,
    /// Whether it works in the computer's memory.
    pub shares_memory: Option<bool>,
    /// How many bytes of its own memory nothing holds now.
    pub free: Option<u64>,
    pub cuda: Cuda,
    pub vulkan: Option<bool>,
    pub metal: Option<bool>,
}

/// What an OS says of one of its display adapters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Adapter {
    pub name: String,
    /// The PCI vendor and device numbers, 0 where it has none.
    pub vendor: u32,
    pub device: u32,
    /// Its PCI address, as `0000:07:00.0`, where the OS says it.
    pub address: Option<String>,
    /// Drawn by software or passed on from another computer.
    pub software: bool,
    pub memory: Option<u64>,
    pub shares_memory: Option<bool>,
    pub free: Option<u64>,
    pub vulkan: Option<bool>,
    pub metal: Option<bool>,
    /// Its driver is one CUDA does not run on.
    pub no_cuda: bool,
}

const NVIDIA: u32 = 0x10de;
const AMD: u32 = 0x1002;
const INTEL: u32 = 0x8086;
const APPLE: u32 = 0x106b;

/// Vendors of adapters that are no graphics card: Microsoft's own, virtual
/// machines' and servers' management displays.
const NOT_CARDS: [u32; 9] = [
    0x1414, 0x1af4, 0x1b36, 0x1234, 0x15ad, 0x80ee, 0x1013, 0x1a03, 0x102b,
];

fn maker(vendor: u32) -> Maker {
    match vendor {
        NVIDIA => Maker::Nvidia,
        AMD => Maker::Amd,
        INTEL => Maker::Intel,
        APPLE => Maker::Apple,
        _ => Maker::Other,
    }
}

/// The vendor of an adapter macOS names, which gives no number for it.
pub fn vendor_of_name(name: &str) -> u32 {
    let has = |word| name.contains(word);
    if has("Apple") {
        APPLE
    } else if has("AMD") || has("Radeon") {
        AMD
    } else if has("NVIDIA") || has("GeForce") {
        NVIDIA
    } else if has("Intel") {
        INTEL
    } else {
        0
    }
}

/// The cards among what the OS listed (`None` when it could not) and what
/// `nvidia-smi` says, which is asked only where it may have something to add.
pub fn cards_from(
    adapters: Option<Vec<Adapter>>,
    ask_nvidia: impl FnOnce() -> Option<nvidia::Told>,
) -> Option<Vec<Card>> {
    let listed = adapters.is_some();
    let mut adapters = adapters.unwrap_or_default();
    adapters.retain(|a| !a.software && !NOT_CARDS.contains(&a.vendor));
    // With no adapter at all, a card may still answer NVIDIA's program, as
    // under Windows' Linux subsystem.
    let ask = adapters.is_empty() || adapters.iter().any(|a| a.vendor == NVIDIA);
    let told = if ask { ask_nvidia() } else { None };
    if !listed && told.is_none() {
        return None;
    }
    let cuda_version = told.as_ref().and_then(|told| told.cuda);
    let mut gpus: Vec<Option<nvidia::Gpu>> = told
        .map(|told| told.gpus.into_iter().map(Some).collect())
        .unwrap_or_default();
    let cuda = |listed: bool| match cuda_version {
        Some((major, minor)) if listed => Cuda::Runs { major, minor },
        _ => Cuda::Unknown,
    };

    let mut unmatched = false;
    let mut cards: Vec<Card> = adapters
        .into_iter()
        .map(|adapter| {
            let maker = maker(adapter.vendor);
            let gpu = (maker == Maker::Nvidia)
                .then(|| take(&mut gpus, &adapter))
                .flatten();
            unmatched |= maker == Maker::Nvidia && gpu.is_none();
            let cuda = if maker != Maker::Nvidia || adapter.no_cuda {
                Cuda::No
            } else {
                cuda(gpu.is_some())
            };
            let name = match &gpu {
                Some(gpu) if adapter.name.is_empty() => gpu.name.clone(),
                _ => adapter.name,
            };
            Card {
                name,
                maker,
                memory: gpu.as_ref().and_then(|g| g.memory).or(adapter.memory),
                shares_memory: adapter.shares_memory,
                free: gpu.as_ref().and_then(|g| g.free).or(adapter.free),
                cuda,
                vulkan: adapter.vulkan,
                metal: adapter.metal,
            }
        })
        .collect();

    // A card the OS does not list as a display adapter. Where one it lists
    // could not be matched, one of these may be that same card.
    if !unmatched {
        cards.extend(gpus.into_iter().flatten().map(|gpu| Card {
            name: gpu.name,
            maker: Maker::Nvidia,
            memory: gpu.memory,
            shares_memory: Some(false),
            free: gpu.free,
            cuda: cuda(true),
            vulkan: None,
            metal: Some(false),
        }));
    }
    Some(cards)
}

/// Takes the one of `gpus` that is `adapter`: by its PCI address where the OS
/// says it, else the first not yet taken of the same model.
fn take(gpus: &mut [Option<nvidia::Gpu>], adapter: &Adapter) -> Option<nvidia::Gpu> {
    gpus.iter_mut()
        .find(|gpu| {
            gpu.as_ref().is_some_and(|gpu| match &adapter.address {
                Some(address) => gpu.address.as_ref() == Some(address),
                None => gpu.device == Some(adapter.device),
            })
        })
        .and_then(Option::take)
}

/// Whether a `GPU Adapter Memory` counter instance, named as
/// `luid_0x00000000_0x0000d9f0_phys_0`, is the adapter with this LUID.
pub fn counter_is_of(instance: &str, high: i32, low: u32) -> bool {
    let prefix = format!("luid_0x{high:08x}_0x{low:08x}_");
    instance.to_ascii_lowercase().starts_with(&prefix)
}
