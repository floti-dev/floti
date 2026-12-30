//! The cards on macOS, from Metal's list of its devices. Listing them makes
//! no queue and submits no work. Metal is macOS's own library, linked like
//! the rest of the OS. A program with no window needs CoreGraphics linked for
//! Metal to answer it.

use objc2_metal::{MTLCopyAllDevices, MTLDevice};

use super::{Adapter, Card, Graphics, cards_from, vendor_of_name};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {}

/// The macOS implementation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Native;

impl Graphics for Native {
    fn cards(&self) -> Option<Vec<Card>> {
        let devices = MTLCopyAllDevices();
        let adapters = (0..devices.count())
            .map(|index| {
                let device = devices.objectAtIndex(index);
                let name = device.name().to_string();
                Adapter {
                    vendor: vendor_of_name(&name),
                    // A virtual machine's.
                    software: name.contains("Paravirtual"),
                    memory: Some(device.recommendedMaxWorkingSetSize()),
                    shares_memory: Some(device.hasUnifiedMemory()),
                    // macOS's build of llama.cpp is Metal's.
                    vulkan: Some(false),
                    metal: Some(true),
                    name,
                    ..Adapter::default()
                }
            })
            .collect();
        cards_from(Some(adapters), || None)
    }
}
