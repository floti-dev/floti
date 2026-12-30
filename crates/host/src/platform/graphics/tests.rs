use std::path::Path;
use std::time::Duration;

use super::nvidia::{self, Gpu, Told};
use super::{Adapter, Card, Cuda, Maker, cards_from, counter_is_of, linux, vendor_of_name};
use crate::testkit::TestDirs;

const GIB: u64 = 1024 * 1024 * 1024;

const HEADER: &str = "| NVIDIA-SMI 610.88     KMD Version: 610.88     CUDA UMD Version: 13.3     |";

fn adapter(name: &str, vendor: u32, device: u32, shares: bool) -> Adapter {
    Adapter {
        name: name.into(),
        vendor,
        device,
        shares_memory: Some(shares),
        memory: Some(8 * GIB),
        ..Adapter::default()
    }
}

fn told(gpus: Vec<Gpu>) -> Told {
    Told {
        cuda: Some((13, 3)),
        gpus,
    }
}

fn gpu(device: u32, address: &str, free: u64) -> Gpu {
    Gpu {
        name: "A card".into(),
        address: Some(address.into()),
        device: Some(device),
        memory: Some(12 * GIB),
        free: Some(free),
    }
}

fn asked_nothing() -> Option<Told> {
    panic!("there is no NVIDIA card to ask about")
}

#[test]
fn a_computer_without_a_card_is_told_from_one_that_could_not_be_looked_at() {
    // A server's management display and Windows' software adapter.
    let mut software = adapter("Basic Render", 0x1414, 0x8c, false);
    software.software = true;
    let others = vec![software, adapter("Management", 0x1a03, 1, false)];
    assert_eq!(cards_from(Some(others), || None), Some(vec![]));
    assert_eq!(cards_from(Some(vec![]), || None), Some(vec![]));
    assert_eq!(cards_from(None, || None), None);
    // Under Windows' Linux subsystem only NVIDIA's program sees the card.
    let seen = cards_from(None, || Some(told(vec![gpu(1, "0000:01:00.0", GIB)]))).unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        seen[0].cuda,
        Cuda::Runs {
            major: 13,
            minor: 3
        }
    );
}

#[test]
fn a_processors_own_graphics_beside_a_card_are_two_cards() {
    let adapters = vec![
        adapter("Integrated", 0x8086, 0x4680, true),
        adapter("Discrete", 0x10de, 0x2208, false),
    ];
    let cards = cards_from(Some(adapters), || {
        Some(told(vec![gpu(0x2208, "0000:07:00.0", 3 * GIB)]))
    })
    .unwrap();
    assert_eq!(
        cards,
        [
            Card {
                name: "Integrated".into(),
                maker: Maker::Intel,
                memory: Some(8 * GIB),
                shares_memory: Some(true),
                free: None,
                cuda: Cuda::No,
                vulkan: None,
                metal: None,
            },
            Card {
                name: "Discrete".into(),
                maker: Maker::Nvidia,
                memory: Some(12 * GIB),
                shares_memory: Some(false),
                free: Some(3 * GIB),
                cuda: Cuda::Runs {
                    major: 13,
                    minor: 3
                },
                vulkan: None,
                metal: None,
            },
        ]
    );
}

#[test]
fn two_of_one_model_get_each_their_own_figures() {
    let card = adapter("Card", 0x10de, 0x2208, false);
    let by_model = cards_from(Some(vec![card.clone(), card.clone()]), || {
        Some(told(vec![
            gpu(0x2208, "0000:01:00.0", GIB),
            gpu(0x2208, "0000:02:00.0", 2 * GIB),
        ]))
    })
    .unwrap();
    assert_eq!(by_model.len(), 2);
    assert_eq!(by_model[0].free, Some(GIB));
    assert_eq!(by_model[1].free, Some(2 * GIB));

    let mut second = card;
    second.address = Some("0000:02:00.0".into());
    let by_address = cards_from(Some(vec![second]), || {
        Some(told(vec![gpu(0x2208, "0000:02:00.0", 2 * GIB)]))
    })
    .unwrap();
    assert_eq!(by_address[0].free, Some(2 * GIB));
}

#[test]
fn cuda_is_unknown_where_nvidias_program_does_not_say_and_amd_has_none() {
    let nvidia = adapter("N", 0x10de, 1, false);
    let amd = adapter("A", 0x1002, 2, false);
    let cards = cards_from(Some(vec![nvidia.clone(), amd]), || None).unwrap();
    assert_eq!(cards[0].cuda, Cuda::Unknown);
    assert_eq!(cards[1].cuda, Cuda::No);
    // A driver older than the version's line.
    let cards = cards_from(Some(vec![nvidia.clone()]), || {
        let mut old = told(vec![gpu(1, "0000:01:00.0", GIB)]);
        old.cuda = None;
        Some(old)
    })
    .unwrap();
    assert_eq!(cards[0].cuda, Cuda::Unknown);
    // A card that cannot be matched is not listed a second time.
    let cards = cards_from(Some(vec![nvidia]), || {
        Some(told(vec![gpu(9, "0000:01:00.0", GIB)]))
    })
    .unwrap();
    assert_eq!(cards.len(), 1);
    let amd_only = vec![adapter("A", 0x1002, 2, false)];
    assert!(cards_from(Some(amd_only), asked_nothing).is_some());
}

#[test]
fn an_apple_processors_graphics_is_apples_and_shares_the_memory() {
    let device = Adapter {
        name: "Apple M2 Pro".into(),
        vendor: vendor_of_name("Apple M2 Pro"),
        memory: Some(21 * GIB),
        shares_memory: Some(true),
        vulkan: Some(false),
        metal: Some(true),
        ..Adapter::default()
    };
    let cards = cards_from(Some(vec![device]), asked_nothing).unwrap();
    assert_eq!(cards[0].maker, Maker::Apple);
    assert_eq!(cards[0].shares_memory, Some(true));
    assert_eq!(cards[0].metal, Some(true));
    assert_eq!(cards[0].cuda, Cuda::No);
    assert_eq!(vendor_of_name("AMD Radeon Pro 5500M"), 0x1002);
    assert_eq!(vendor_of_name("Intel(R) UHD Graphics 630"), 0x8086);
}

#[test]
fn nvidias_answers_are_read() {
    let said = "00000000:0A:00.0, 0x220810DE, 12288, 4377, NVIDIA GeForce RTX, Ti\n\
                00000000:0B:00.0, [N/A], [N/A], [N/A], Old\n";
    let gpus = nvidia::gpus(said);
    assert_eq!(gpus[0].address.as_deref(), Some("0000:0a:00.0"));
    assert_eq!(gpus[0].device, Some(0x2208));
    assert_eq!(gpus[0].memory, Some(12 * GIB));
    assert_eq!(gpus[0].free, Some(4377 * 1024 * 1024));
    assert_eq!(gpus[0].name, "NVIDIA GeForce RTX, Ti");
    assert_eq!(
        (gpus[1].device, gpus[1].memory, gpus[1].free),
        (None, None, None)
    );
    assert_eq!(nvidia::cuda_version(HEADER), Some((13, 3)));
    assert_eq!(
        nvidia::cuda_version("Driver Version: 550.1  CUDA Version: 12.4 |"),
        Some((12, 4))
    );
    assert_eq!(nvidia::cuda_version("CUDA Version: N/A"), None);
}

#[test]
fn a_computer_without_nvidias_program_has_nothing_said_and_no_error() {
    let dirs = TestDirs::new();
    let absent = dirs.root().join("nvidia-smi");
    assert_eq!(nvidia::ask(std::slice::from_ref(&absent)), None);
    assert_eq!(nvidia::run(&absent, &[], Duration::from_secs(5)), None);
}

#[test]
fn a_memory_counter_is_matched_to_its_adapter() {
    let name = "luid_0x00000000_0x0000D9F0_phys_0";
    assert!(counter_is_of(name, 0, 0xd9f0));
    assert!(!counter_is_of(name, 0, 0xd9f));
    assert!(!counter_is_of(name, 1, 0xd9f0));
}

fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn linux_reads_each_card_from_the_kernels_files() {
    let dirs = TestDirs::new();
    let root = dirs.root();
    assert_eq!(linux::adapters(root), None);
    std::fs::create_dir_all(root.join("sys/class")).unwrap();
    assert_eq!(linux::adapters(root), Some(vec![]));

    for (card, vendor, device, address) in [
        ("card0", "0x8086", "0x4680", "0000:00:02.0"),
        ("card1", "0x1002", "0x73bf", "0000:03:00.0"),
        ("card2", "0x1002", "0x164e", "0000:0c:00.0"),
    ] {
        let at = format!("sys/class/drm/{card}/device");
        put(root, &format!("{at}/vendor"), &format!("{vendor}\n"));
        put(root, &format!("{at}/device"), &format!("{device}\n"));
        put(
            root,
            &format!("{at}/uevent"),
            &format!("DRIVER=x\nPCI_SLOT_NAME={address}\n"),
        );
    }
    put(root, "sys/class/drm/card1-HDMI-A-1/status", "connected");
    put(root, "sys/class/drm/card3/device/uevent", "DRIVER=vkms\n");
    let amd = "sys/class/drm/card1/device";
    put(root, &format!("{amd}/mem_info_vram_total"), "1000\n");
    put(root, &format!("{amd}/mem_info_vram_used"), "400\n");
    put(root, &format!("{amd}/hwmon/hwmon2/in0_input"), "1");
    put(
        root,
        "sys/class/drm/card2/device/hwmon/hwmon3/in1_input",
        "1",
    );
    put(
        root,
        "usr/share/hwdata/pci.ids",
        "1002  AMD\n\t73bf  Navi 21\n8086  Intel\n\t73bf  Another\n",
    );
    put(root, "usr/lib/libvulkan.so.1", "");
    put(root, "usr/share/vulkan/icd.d/radeon_icd.x86_64.json", "{}");
    put(root, "usr/share/vulkan/icd.d/lvp_icd.x86_64.json", "{}");

    let found = linux::adapters(root).unwrap();
    assert_eq!(found.len(), 3, "{found:?}");
    let [intel, card, chip] = &found[..] else {
        unreachable!()
    };
    assert_eq!(
        (intel.shares_memory, intel.vulkan),
        (Some(true), Some(false))
    );
    assert_eq!(intel.name, "Graphics (8086:4680)");
    assert_eq!(card.name, "Navi 21");
    assert_eq!(
        (card.shares_memory, card.memory, card.free),
        (Some(false), Some(1000), Some(600))
    );
    assert_eq!(card.vulkan, Some(true));
    assert_eq!((chip.shares_memory, chip.free), (Some(true), None));
}
