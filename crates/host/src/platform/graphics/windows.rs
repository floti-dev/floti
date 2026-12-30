//! The cards on Windows, from DXCore, which lists adapters without making a
//! device on one, so no card's driver is loaded and none is woken. Its library
//! is Windows' own, loaded when first asked for, as a Windows before 2004 has
//! none. Free memory comes from the counters Task Manager shows, and whether
//! there is Vulkan from where Vulkan's loader looks for drivers, neither of
//! which loads anything of the card's.

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};

use windows_com::Win32::Graphics::DXCore::{
    DXCORE_ADAPTER_ATTRIBUTE_D3D11_GRAPHICS, DXCoreAdapterProperty, DXCoreHardwareID,
    DedicatedAdapterMemory, DriverDescription, HardwareID, IDXCoreAdapter, IDXCoreAdapterFactory,
    IDXCoreAdapterList, InstanceLuid, IsHardware, IsIntegrated,
};
use windows_com::core::{GUID, HRESULT, Interface};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_LARGE, PDH_MORE_DATA, PdhAddEnglishCounterW,
    PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ, RegCloseKey,
    RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW,
};

use super::{Adapter, Card, Graphics, cards_from, counter_is_of, nvidia};

/// The Windows implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Graphics for Native {
    fn cards(&self) -> Option<Vec<Card>> {
        cards_from(adapters(), || nvidia::ask(&nvidia_places()))
    }
}

fn environment_folder(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// Where the driver puts `nvidia-smi`: in System32 now, and before in its own
/// folder.
fn nvidia_places() -> Vec<PathBuf> {
    let system =
        environment_folder("SystemRoot").map(|root| root.join("System32").join("nvidia-smi.exe"));
    let own = environment_folder("ProgramFiles")
        .map(|files| files.join(r"NVIDIA Corporation\NVSMI\nvidia-smi.exe"));
    system.into_iter().chain(own).collect()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// DXCore's factory, loaded from System32 alone and kept loaded.
fn factory() -> Option<IDXCoreAdapterFactory> {
    type Create = unsafe extern "system" fn(*const GUID, *mut *mut c_void) -> HRESULT;
    let name = wide("dxcore.dll");
    // SAFETY: the name ends in a zero.
    let library =
        unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if library.is_null() {
        return None;
    }
    // SAFETY: the library is loaded and the name ends in a zero.
    let found = unsafe { GetProcAddress(library, c"DXCoreCreateAdapterFactory".as_ptr().cast()) }?;
    // SAFETY: this is the signature DXCore declares it with.
    let create: Create = unsafe { std::mem::transmute(found) };
    let mut made = null_mut();
    // SAFETY: the identifier and the place for the answer are valid, and on
    // success the answer is a factory whose reference is ours.
    unsafe {
        create(&IDXCoreAdapterFactory::IID, &mut made).ok().ok()?;
        (!made.is_null()).then(|| IDXCoreAdapterFactory::from_raw(made))
    }
}

/// A property of a fixed size.
///
/// # Safety
/// `T` must be the type DXCore documents for `property`, and all zeros a valid
/// value of it.
unsafe fn property<T>(adapter: &IDXCoreAdapter, property: DXCoreAdapterProperty) -> Option<T> {
    // SAFETY: all zeros is a value of `T`, as the caller says.
    let mut value: T = unsafe { std::mem::zeroed() };
    let place = (&raw mut value).cast();
    // SAFETY: `place` is valid for the size given.
    unsafe { adapter.GetProperty(property, size_of::<T>(), place) }.ok()?;
    Some(value)
}

fn description(adapter: &IDXCoreAdapter) -> Option<String> {
    // SAFETY: the property is a string, whose size it says.
    let size = unsafe { adapter.GetPropertySize(DriverDescription) }.ok()?;
    let mut text = vec![0u8; size];
    // SAFETY: `text` has the size given.
    unsafe { adapter.GetProperty(DriverDescription, size, text.as_mut_ptr().cast()) }.ok()?;
    let end = text.iter().position(|&byte| byte == 0).unwrap_or(size);
    Some(String::from_utf8_lossy(&text[..end]).into_owned())
}

/// A `LUID`, which DXCore gives an adapter until the computer restarts.
#[repr(C)]
struct Luid {
    low: u32,
    high: i32,
}

fn adapters() -> Option<Vec<Adapter>> {
    let factory = factory()?;
    // SAFETY: the list of attributes is valid for the call.
    let list: IDXCoreAdapterList =
        unsafe { factory.CreateAdapterList(&[DXCORE_ADAPTER_ATTRIBUTE_D3D11_GRAPHICS]) }.ok()?;
    let vulkan = Vulkan::look();
    let mut usage = None;
    let mut found = Vec::new();
    // SAFETY: the list is alive.
    for index in 0..unsafe { list.GetAdapterCount() } {
        // SAFETY: the index is within the count.
        let adapter: IDXCoreAdapter = unsafe { list.GetAdapter(index) }.ok()?;
        // SAFETY: each type is the one DXCore documents for the property.
        let (hardware, integrated, id, memory, luid) = unsafe {
            (
                property::<bool>(&adapter, IsHardware),
                property::<bool>(&adapter, IsIntegrated),
                property::<DXCoreHardwareID>(&adapter, HardwareID),
                property::<u64>(&adapter, DedicatedAdapterMemory),
                property::<Luid>(&adapter, InstanceLuid),
            )
        };
        let id = id.unwrap_or_default();
        let free = match (integrated, memory, luid) {
            (Some(false), Some(total), Some(luid)) => usage
                .get_or_insert_with(dedicated_usage)
                .iter()
                .filter(|(name, _)| counter_is_of(name, luid.high, luid.low))
                .map(|(_, used)| *used)
                .reduce(|a, b| a + b)
                .map(|used| total.saturating_sub(used)),
            _ => None,
        };
        found.push(Adapter {
            name: description(&adapter).unwrap_or_default(),
            vendor: id.vendorID,
            device: id.deviceID,
            address: None,
            software: hardware == Some(false),
            memory,
            shares_memory: integrated,
            free,
            vulkan: vulkan.of(id.vendorID),
            metal: Some(false),
            no_cuda: false,
        });
    }
    Some(found)
}

/// The dedicated memory in use on each adapter, by the counter's instance
/// name. Empty when the counters could not be read.
fn dedicated_usage() -> Vec<(String, u64)> {
    let mut query = null_mut();
    // SAFETY: a null source means the live counters.
    if unsafe { PdhOpenQueryW(null(), 0, &mut query) } != 0 {
        return Vec::new();
    }
    let found = collect(query);
    // SAFETY: the query was opened and is closed once.
    unsafe { PdhCloseQuery(query) };
    found.unwrap_or_default()
}

fn collect(query: *mut c_void) -> Option<Vec<(String, u64)>> {
    let path = wide(r"\GPU Adapter Memory(*)\Dedicated Usage");
    let mut counter = null_mut();
    // SAFETY: the query is open and the path ends in a zero.
    let added = unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) };
    // SAFETY: the query is open.
    if added != 0 || unsafe { PdhCollectQueryData(query) } != 0 {
        return None;
    }
    let (mut size, mut count) = (0u32, 0u32);
    // SAFETY: with no buffer it says the size it needs.
    let status = unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut size, &mut count, null_mut())
    };
    if status != PDH_MORE_DATA {
        return None;
    }
    // Of 64-bit words, so that the items in it are aligned.
    let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
    let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    // SAFETY: the buffer holds `size` bytes.
    let status = unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut size, &mut count, items)
    };
    if status != 0 {
        return None;
    }
    // SAFETY: it wrote `count` items at the buffer's start.
    let items = unsafe { std::slice::from_raw_parts(items, count as usize) };
    Some(
        items
            .iter()
            // Valid, or valid and new.
            .filter(|item| item.FmtValue.CStatus <= 1)
            .filter_map(|item| {
                // SAFETY: each name is a zero-ended string in the buffer.
                let name = unsafe { from_wide_pointer(item.szName) };
                // SAFETY: the value was asked for as a 64-bit number.
                let used = unsafe { item.FmtValue.Anonymous.largeValue };
                Some((name, u64::try_from(used).ok()?))
            })
            .collect(),
    )
}

/// # Safety
/// `text` must point to UTF-16 ending in a zero.
unsafe fn from_wide_pointer(text: *const u16) -> String {
    let mut length = 0;
    // SAFETY: the string ends in a zero, as the caller says.
    while unsafe { *text.add(length) } != 0 {
        length += 1;
    }
    // SAFETY: `length` units are before the zero.
    let units = unsafe { std::slice::from_raw_parts(text, length) };
    OsString::from_wide(units).to_string_lossy().into_owned()
}

/// A registry key open for reading.
struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: it was opened and is closed once.
        unsafe { RegCloseKey(self.0) };
    }
}

impl Key {
    fn open(under: HKEY, path: &str) -> Option<Self> {
        let path = wide(path);
        let mut key = null_mut();
        // SAFETY: the path ends in a zero and `key` is a place for the answer.
        let status = unsafe { RegOpenKeyExW(under, path.as_ptr(), 0, KEY_READ, &mut key) };
        (status == 0).then_some(Self(key))
    }

    fn subkeys(&self) -> Vec<String> {
        (0..)
            .map_while(|index| {
                let mut name = [0u16; 256];
                let mut length = name.len() as u32;
                // SAFETY: `name` holds `length` units.
                let status = unsafe {
                    RegEnumKeyExW(
                        self.0,
                        index,
                        name.as_mut_ptr(),
                        &mut length,
                        null(),
                        null_mut(),
                        null_mut(),
                        null_mut(),
                    )
                };
                (status == 0).then(|| String::from_utf16_lossy(&name[..length as usize]))
            })
            .collect()
    }

    /// The text of a value, or of its first line when it has several.
    fn text(&self, value: &str) -> Option<String> {
        let value = wide(value);
        let mut text = [0u16; 1024];
        let mut bytes = size_of_val(&text) as u32;
        // SAFETY: `text` holds `bytes` bytes and the name ends in a zero.
        let status = unsafe {
            RegGetValueW(
                self.0,
                null(),
                value.as_ptr(),
                RRF_RT_REG_SZ | RRF_RT_REG_MULTI_SZ,
                null_mut(),
                text.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if status != 0 {
            return None;
        }
        let end = text.iter().position(|&unit| unit == 0).unwrap_or(0);
        Some(String::from_utf16_lossy(&text[..end]))
    }

    fn values(&self) -> u32 {
        let mut count = 0;
        // SAFETY: only the number of values is asked for.
        let status = unsafe {
            RegQueryInfoKeyW(
                self.0,
                null_mut(),
                null_mut(),
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut count,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if status == 0 { count } else { 0 }
    }
}

/// The device classes a driver names its Vulkan manifest under: display
/// adapters and software components.
const CLASSES: [&str; 2] = [
    r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}",
    r"SYSTEM\CurrentControlSet\Control\Class\{5c4c3332-344d-483c-8739-259e934c9cc8}",
];

/// Where Vulkan's loader finds drivers.
struct Vulkan {
    loader: bool,
    /// The hardware ids of the devices that name a driver, in lower case.
    devices: Vec<String>,
    /// Drivers are listed for the computer, with no card named.
    unattributed: bool,
}

impl Vulkan {
    fn look() -> Self {
        let loader = environment_folder("SystemRoot")
            .is_some_and(|root| root.join(r"System32\vulkan-1.dll").is_file());
        let mut devices = Vec::new();
        for class in CLASSES {
            let Some(class) = Key::open(HKEY_LOCAL_MACHINE, class) else {
                continue;
            };
            for name in class.subkeys() {
                if let Some(device) = Key::open(class.0, &name)
                    && device.text("VulkanDriverName").is_some()
                {
                    let id = device.text("MatchingDeviceId").unwrap_or_default();
                    devices.push(id.to_ascii_lowercase());
                }
            }
        }
        let unattributed = Key::open(HKEY_LOCAL_MACHINE, r"SOFTWARE\Khronos\Vulkan\Drivers")
            .is_some_and(|key| key.values() > 0);
        Self {
            loader,
            devices,
            unattributed,
        }
    }

    fn of(&self, vendor: u32) -> Option<bool> {
        let vendor = format!("ven_{vendor:04x}");
        if !self.loader {
            Some(false)
        } else if self.devices.iter().any(|id| id.contains(&vendor)) {
            Some(true)
        } else if self.unattributed || self.devices.iter().any(|id| !id.contains("ven_")) {
            None
        } else {
            Some(false)
        }
    }
}
