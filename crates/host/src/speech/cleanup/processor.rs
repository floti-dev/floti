//! What the cleanup engine needs of the processor. It is built for this alone
//! (`crates/cleanup-engine/scripts/settings.sh`), and would end at once on
//! another.

/// What this computer's processor lacks for it, as a sentence, if it does.
#[cfg(target_arch = "x86_64")]
pub fn lacks() -> Option<&'static str> {
    let has_all = is_x86_feature_detected!("avx2")
        && is_x86_feature_detected!("fma")
        && is_x86_feature_detected!("f16c")
        && is_x86_feature_detected!("bmi2");
    (!has_all).then_some("Improved dictation needs a processor with AVX2, which this one lacks.")
}

#[cfg(target_arch = "aarch64")]
pub fn lacks() -> Option<&'static str> {
    let has_all = std::arch::is_aarch64_feature_detected!("dotprod");
    (!has_all).then_some("This computer's processor is too old for Improved dictation.")
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
pub fn lacks() -> Option<&'static str> {
    Some("This computer's processor is not one Improved dictation runs on.")
}
