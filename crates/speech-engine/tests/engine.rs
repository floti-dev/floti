//! The program without its model, which needs no speech runtime.

#[path = "../src/engine/mod.rs"]
mod engine;

/// What it asks of the system, which speech-engine.yml tries on each.
#[cfg(feature = "model")]
#[path = "../src/cores.rs"]
mod cores;

#[cfg(feature = "model")]
#[test]
fn the_computer_has_cores_and_no_more_fast_ones_than_that() {
    let (fast, all) = (cores::fast(), cores::all());
    println!("{fast:?} of {all} cores are fast");
    assert!(all > 0);
    assert!(fast.is_none_or(|fast| (1..=all).contains(&fast)));
    // These two always say.
    assert!(fast.is_some() || cfg!(target_os = "linux"));
}
