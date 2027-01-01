use super::*;

/// A tone that rises, over a saw.
fn made_up(samples: usize) -> Vec<f32> {
    let sample = |at: usize| (at * at / 7 % 2_000) as f32 - 1_000.0 + (at % 37 * 50) as f32;
    (0..samples).map(|at| sample(at) / 32_768.0).collect()
}

#[test]
fn it_is_what_numpy_works_out_of_the_same_sound() {
    let bands = Features::new().of(&made_up(3_300));
    assert_eq!((bands.frames, bands.valid), (21, 20));
    let of_numpy = [
        (0, [-4.1584, 1.9309, 0.4735, -2.4088, -2.4283]),
        (1, [0.6141, 1.5821, 2.0451, -0.847, -0.569]),
        (10, [0.3973, -0.7488, 0.0079, 0.1546, 0.2965]),
        (19, [0.2285, -0.117, -0.3072, -0.1135, -0.1638]),
        (20, [0.0; 5]),
    ];
    for (frame, values) in of_numpy {
        for (band, value) in [0, 5, 40, 90, 127].into_iter().zip(values) {
            let here = bands.values[band * bands.frames + frame];
            assert!(
                (here - value).abs() < 2e-4,
                "{here} for {value}, band {band} of frame {frame}"
            );
        }
    }
}

#[test]
fn a_sound_of_any_length_has_numbers_only() {
    for samples in [0, 1, 159, 160, 1_600, 16_001] {
        for sound in [vec![0.0; samples], made_up(samples)] {
            let bands = Features::new().of(&sound);
            assert_eq!(bands.values.len(), BANDS * (samples / 160 + 1));
            assert!(
                bands.values.iter().all(|value| value.is_finite()),
                "{samples}"
            );
        }
    }
}
