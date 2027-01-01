//! What processor this is, as the way the runtime lays weights out depends on it.

/// Its name, and what it can do that the runtime looks at.
pub fn name() -> String {
    let mut name = system::name();
    for (feature, has) in features() {
        if has {
            name.push_str(" +");
            name.push_str(feature);
        }
    }
    // It is one line of a file.
    name.replace(char::is_control, " ")
}

#[cfg(target_arch = "x86_64")]
fn features() -> Vec<(&'static str, bool)> {
    macro_rules! look {
        ($($feature:tt)*) => { vec![$(($feature, std::arch::is_x86_feature_detected!($feature))),*] };
    }
    look!("sse4.1" "avx" "f16c" "fma" "avx2" "avxvnni" "avxvnniint8" "avxvnniint16" "avx512f" "avx512bw"
          "avx512dq" "avx512vl" "avx512vnni" "avx512bf16" "avx512fp16")
}

#[cfg(target_arch = "aarch64")]
fn features() -> Vec<(&'static str, bool)> {
    macro_rules! look {
        ($($feature:tt)*) => { vec![$(($feature, std::arch::is_aarch64_feature_detected!($feature))),*] };
    }
    look!("fp16" "dotprod" "i8mm" "bf16" "sve" "sve2")
}

/// The name a processor of this kind says itself, the same under every system.
#[cfg(target_arch = "x86_64")]
mod system {
    use std::arch::x86_64::__cpuid;

    pub fn name() -> String {
        const FIRST: u32 = 0x8000_0002;
        const LAST: u32 = 0x8000_0004;
        let version = __cpuid(1).eax;
        let mut letters = Vec::new();
        if __cpuid(0x8000_0000).eax >= LAST {
            for leaf in FIRST..=LAST {
                let told = __cpuid(leaf);
                for four in [told.eax, told.ebx, told.ecx, told.edx] {
                    letters.extend(four.to_le_bytes());
                }
            }
        }
        letters.retain(|letter| *letter != 0);
        format!(
            "x86_64 {version:x} {}",
            String::from_utf8_lossy(&letters).trim()
        )
    }
}

#[cfg(all(target_arch = "aarch64", target_os = "macos"))]
mod system {
    pub fn name() -> String {
        let mut letters = [0_u8; 128];
        let mut size = letters.len();
        // SAFETY: the name ends in a zero, and it writes at most `size` bytes.
        let answer = unsafe {
            libc::sysctlbyname(
                c"machdep.cpu.brand_string".as_ptr(),
                letters.as_mut_ptr().cast(),
                &raw mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        let told = if answer == 0 { &letters[..size] } else { &[] };
        format!(
            "aarch64 {}",
            String::from_utf8_lossy(told).trim_end_matches('\0')
        )
    }
}

#[cfg(all(target_arch = "aarch64", target_os = "linux"))]
mod system {
    pub fn name() -> String {
        // Each kind of core once: a processor may have two.
        let told = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
        let says = |line: &&str| {
            let names = ["Features", "CPU implementer", "CPU variant", "CPU part"];
            names.iter().any(|name| line.starts_with(name))
        };
        let lines: std::collections::BTreeSet<&str> = told.lines().filter(says).collect();
        format!(
            "aarch64 {}",
            lines.into_iter().collect::<Vec<_>>().join(", ")
        )
    }
}

#[cfg(all(target_arch = "aarch64", target_os = "windows"))]
mod system {
    pub fn name() -> String {
        // The system sets it for every program.
        let name = std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default();
        format!("aarch64 {name}")
    }
}
