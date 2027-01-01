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
fn a_file_made_that_was_written_since_does_not_fit() {
    let made = Made::new();
    made.write(lay_out).unwrap();
    let file = made.packed().join("a.onnx");
    let then = fs::metadata(&file).unwrap().modified().unwrap();
    fs::write(&file, "LAID OUT").unwrap();
    let file = File::options().write(true).open(&file).unwrap();
    file.set_modified(then + Duration::from_secs(1)).unwrap();
    assert!(!made.fits(&HERE));
    file.set_modified(then).unwrap();
    assert!(made.fits(&HERE));
}

/// What is beside the model.
fn beside(made: &Made) -> Vec<String> {
    let entries = fs::read_dir(&made.0).unwrap();
    let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<String> = names.filter(|name| name != "model").collect();
    names.sort();
    names
}

#[test]
fn one_that_fails_leaves_nothing_and_takes_nothing_of_another() {
    let made = Made::new();
    // As others would name theirs, one of which had this process's number.
    let others = [
        "packed.new".to_owned(),
        format!("packed.{}-0.new", std::process::id()),
    ];
    for other in &others {
        fs::create_dir(made.0.join(other)).unwrap();
        fs::write(made.0.join(other).join("half"), "of it").unwrap();
    }
    let before = beside(&made);
    let full = made.write(|folder| {
        lay_out(folder)?;
        Err(io::ErrorKind::StorageFull.into())
    });
    assert_eq!(full.unwrap_err().kind(), io::ErrorKind::StorageFull);
    assert_eq!(beside(&made), before);
    made.write(lay_out).unwrap();
    assert!(made.fits(&HERE) && !made.packed().join("half").exists());
    assert!(
        others
            .iter()
            .all(|other| made.0.join(other).join("half").exists())
    );
}

#[test]
fn one_that_fits_is_left_as_it_is_and_anything_else_too() {
    let made = Made::new();
    made.write(lay_out).unwrap();
    made.write(|_| panic!("it is there")).unwrap();
    // The model is another now, and an engine may still use what was made of the last.
    fs::write(made.model().join("a.weights"), "another").unwrap();
    let refused = |folder: &Path| {
        let why = write(&HERE, &made.model(), &sources(), folder, |_| {
            panic!("it is there")
        });
        assert_eq!(why.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
    };
    refused(&made.packed());
    assert!(made.packed().join("a.onnx").exists());
    refused(&made.model());
    assert!(made.model().join("a.onnx").exists());
    let empty = made.0.join("empty");
    fs::create_dir(&empty).unwrap();
    refused(&empty);
}

#[test]
fn of_two_at_once_one_is_taken_and_both_are_well() {
    let made = Made::new();
    let first = |folder: &Path| {
        lay_out(folder)?;
        // The other begins and is done while this one is at it.
        made.write(lay_out)
    };
    made.write(first).unwrap();
    assert!(made.fits(&HERE));
    assert_eq!(beside(&made), ["packed"]);
    // The other made it of another model, and this one is no better than none.
    let made = Made::new();
    let first = |folder: &Path| {
        lay_out(folder)?;
        fs::create_dir(made.packed())?;
        fs::write(made.packed().join("other"), "")
    };
    assert!(made.write(first).is_err());
    assert_eq!(beside(&made), ["packed"]);
    assert!(made.packed().join("other").exists());
}
