use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use super::*;

const HERE: For = For {
    runtime: "1.32.0",
    processor: "x86_64 +avx2",
};

/// A model of two files in a folder of its own, which goes with it.
struct Made(PathBuf);

impl Made {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "floti-layout-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(folder.join("model")).unwrap();
        fs::write(folder.join("model/a.onnx"), "graph").unwrap();
        fs::write(folder.join("model/a.weights"), "weights").unwrap();
        Self(folder)
    }

    fn model(&self) -> PathBuf {
        self.0.join("model")
    }

    fn packed(&self) -> PathBuf {
        self.0.join("packed")
    }

    fn write(&self, make: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
        write(&HERE, &self.model(), &sources(), &self.packed(), make)
    }

    fn fits(&self, made_for: &For) -> bool {
        fits(made_for, &self.model(), &sources(), &self.packed())
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sources() -> Vec<String> {
    vec!["a.onnx".into(), "a.weights".into()]
}

fn lay_out(folder: &Path) -> io::Result<()> {
    fs::write(folder.join("a.onnx"), "laid out")
}

#[test]
fn it_fits_this_computer_and_this_runtime_only() {
    let made = Made::new();
    assert!(!made.fits(&HERE), "there is none yet");
    made.write(lay_out).unwrap();
    assert!(made.fits(&HERE));
    assert!(!made.fits(&For {
        runtime: "1.33.0",
        ..HERE
    }));
    assert!(!made.fits(&For {
        processor: "x86_64 +avx2 +avx512f",
        ..HERE
    }));
    assert!(!made.fits(&For {
        processor: "x86_64",
        ..HERE
    }));
}

#[test]
fn it_fits_what_it_was_made_of_only() {
    let made = Made::new();
    made.write(lay_out).unwrap();
    // The same size.
    fs::write(made.model().join("a.weights"), "WEIGHTS").unwrap();
    assert!(!made.fits(&HERE));
    // The same again, written later.
    fs::write(made.model().join("a.weights"), "weights").unwrap();
    assert!(made.fits(&HERE));
    let more = [sources(), vec!["b.onnx".into()]].concat();
    assert!(!fits(&HERE, &made.model(), &more, &made.packed()));
    fs::remove_file(made.model().join("a.weights")).unwrap();
    assert!(!made.fits(&HERE));
}

#[test]
fn a_large_file_is_read_again_only_when_its_time_is_another() {
    let made = Made::new();
    let weights = made.model().join("a.weights");
    let of = |letter: u8| {
        fs::write(&weights, vec![letter; LARGE as usize + 1]).unwrap();
        File::options().write(true).open(&weights).unwrap()
    };
    let then = UNIX_EPOCH + Duration::from_secs(1_000_000);
    of(1).set_modified(then).unwrap();
    made.write(lay_out).unwrap();
    assert!(made.fits(&HERE));
    of(1).set_modified(then).unwrap();
    assert!(made.fits(&HERE));
    let later = then + Duration::from_secs(1);
    of(1).set_modified(later).unwrap();
    assert!(made.fits(&HERE), "the same, at another time");
    of(2).set_modified(later).unwrap();
    assert!(!made.fits(&HERE));
}

#[test]
fn a_damaged_one_does_not_fit() {
    let made = Made::new();
    made.write(lay_out).unwrap();
    let key = made.packed().join(KEY);
    let whole = fs::read_to_string(&key).unwrap();
    for wrong in ["", "form 0\n", &whole.replace("made ", "mode ")] {
        fs::write(&key, wrong).unwrap();
        assert!(!made.fits(&HERE), "{wrong}");
    }
    fs::write(&key, whole).unwrap();
    assert!(made.fits(&HERE));
    fs::write(made.packed().join("a.onnx"), "laid").unwrap();
    assert!(!made.fits(&HERE), "cut off");
    fs::remove_file(made.packed().join("a.onnx")).unwrap();
    assert!(!made.fits(&HERE), "gone");
}

#[test]
fn one_that_was_not_done_is_not_there_and_is_cleared_away_by_the_next() {
    let made = Made::new();
    let unfinished = made.0.join("packed.new");
    assert!(
        made.write(|_| Err(io::ErrorKind::StorageFull.into()))
            .is_err()
    );
    assert!(!made.packed().exists() && !unfinished.exists());
    fs::create_dir(&unfinished).unwrap();
    fs::write(unfinished.join("half"), "of it").unwrap();
    made.write(lay_out).unwrap();
    assert!(made.fits(&HERE) && !unfinished.exists());
    assert!(!made.packed().join("half").exists());
    // And one that is there is replaced.
    made.write(|folder| fs::write(folder.join("b.onnx"), ""))
        .unwrap();
    assert!(made.fits(&HERE) && !made.packed().join("a.onnx").exists());
}

#[test]
fn a_folder_with_something_else_in_it_is_left_alone() {
    let made = Made::new();
    // The model's own, by mistake.
    let model = made.model();
    assert!(write(&HERE, &model, &sources(), &model, lay_out).is_err());
    assert_eq!(fs::read_to_string(model.join("a.onnx")).unwrap(), "graph");
    // An empty one is taken.
    fs::create_dir(made.packed()).unwrap();
    made.write(lay_out).unwrap();
    assert!(made.fits(&HERE));
}
