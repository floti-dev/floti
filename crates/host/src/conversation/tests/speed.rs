//! Run only on request, through `pnpm test:speed` (docs/TESTING.md).

use super::*;
use crate::testkit::FakeCodex;

/// What a picture costs a tail is the look at its first bytes. The same
/// record with parts no reader takes for pictures is the measure, so the
/// budget holds on any machine.
#[test]
#[ignore = "a speed budget: runs only on request, through `pnpm test:speed`"]
fn a_record_full_of_pictures_is_read_as_fast_as_one_without() {
    let mut whole = pictures::jpeg(1600, 900, 2_000);
    whole.resize(300 * 1024, 0x5a);
    let best = |bytes: &[u8]| {
        let fx = Fixture::new();
        for n in 0..200 {
            let of = format!("a{n}");
            fx.write(&(call(&of) + &seen(&format!("r{n}"), &of, "image", bytes)));
        }
        let read = || {
            let mut tail = fx.tail();
            let from = Instant::now();
            tail.read().unwrap();
            let took = from.elapsed();
            (took, tail.latest().blocks[0].pictures.len())
        };
        (0..8).map(|_| read()).min().unwrap()
    };
    let (with, found) = best(&whole);
    assert_eq!(found, 1);
    // The first byte is what makes it a picture.
    whole[0] = 0;
    let (without, found) = best(&whole);
    assert_eq!(found, 0);
    println!("200 pictures of 300 KB: {with:?}, and {without:?} as anything else");
    assert!(with < without.mul_f64(1.25), "{with:?} against {without:?}");
}

/// What a conversation of weeks looks like: `megabytes` of prompts, answers,
/// commands with long outputs, edits with their files and a picture now and
/// then.
fn grown(fx: &Fixture, megabytes: u64) {
    use std::io::BufWriter;
    let file = std::fs::File::create(&fx.file).unwrap();
    let mut file = BufWriter::with_capacity(1 << 20, file);
    let words = "let held = self.place.take().filter(|place| place.file == file); // \"kept\"\n";
    let (short, long) = (words.repeat(12), words.repeat(140));
    let mut photo = pictures::jpeg(1600, 900, 2_000);
    photo.resize(300 * 1024, 0x5a);
    let mut written = 0;
    let mut n = 0;
    while written < megabytes << 20 {
        let of = format!("a{n}");
        let mut turn = row(
            "assistant",
            &format!("t{n}"),
            json!([{ "type": "text", "text": short }]),
        );
        turn += &call(&of);
        turn += &match n % 40 {
            39 => seen(&format!("r{n}"), &of, "image", &photo),
            n if n % 4 == 0 => edit(&format!("r{n}"), &of, &format!("src/{n}.rs"), 60),
            _ => result(&format!("r{n}"), &of, &long),
        };
        if n % 20 == 0 {
            turn += &prompt(&format!("u{n}"));
        }
        file.write_all(turn.as_bytes()).unwrap();
        written += turn.len() as u64;
        n += 1;
    }
    file.flush().unwrap();
    println!("{megabytes} MB, {n} turns");
}

/// The latest blocks of a conversation of weeks are there at once with nothing
/// kept of it, and nothing but the first whole reading goes through all of it.
#[test]
#[ignore = "a speed budget: runs only on request, through `pnpm test:speed`"]
fn a_conversation_of_650_mb_opens_at_once() {
    let took = |what: &str, budget: u64, run: &mut dyn FnMut()| {
        let from = Instant::now();
        run();
        let took = from.elapsed();
        println!("  {what}: {took:?}");
        assert!(took < Duration::from_millis(budget), "{what}: {took:?}");
    };
    // Codex's blocks are named by their lines, which have to be counted.
    let dirs = TestDirs::new();
    let fake = FakeCodex::install(&dirs);
    let folder = fake.home().join("sessions/2026/10/09");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("rollout-2026-10-09T08-53-20-{ID}.jsonl"));
    let said = json!({
        "timestamp": "2026-10-09T08:53:20.000Z", "type": "response_item",
        "payload": { "type": "message", "role": "assistant",
                     "content": [{ "type": "output_text", "text": "word ".repeat(800) }] },
    });
    let some = format!("{said}\n").repeat(256);
    let mut record = std::fs::File::create(&file).unwrap();
    for _ in 0..(650 << 20) / some.len() {
        record.write_all(some.as_bytes()).unwrap();
    }
    drop(record);
    let codex: Arc<dyn AgentBackend> = Arc::new(fake.backend());
    println!("650 MB of Codex");
    let readings = Readings::default();
    took("the latest blocks", 200, &mut || {
        let mut tail = readings.follow(&codex, ID.to_owned());
        tail.read_latest().unwrap();
        assert!(!tail.is_whole());
    });
    drop(dirs);

    for megabytes in [1, 650] {
        let fx = Fixture::new();
        grown(&fx, megabytes);
        let readings = Readings::default();
        let follow = || readings.follow(&fx.backend, ID.to_owned());
        let mut tail = follow();
        took("the latest blocks", 200, &mut || {
            tail.read_latest().unwrap();
        });
        let first = tail.latest().blocks[0].id.clone();
        let mut early = None;
        took("a page before the whole is read", 200, &mut || {
            early = page(&readings, &fx.backend, ID, &first, 60).unwrap();
        });
        took("the whole record", 60_000, &mut || {
            tail.read().unwrap();
        });
        let mut late = None;
        took("a page after", 200, &mut || {
            late = page(&readings, &fx.backend, ID, &first, 60).unwrap();
        });
        assert_eq!(early, late);
        drop(tail);
        fx.write(&prompt("more"));
        took("opening it again", 50, &mut || {
            follow().read_latest().unwrap();
        });
    }
}
