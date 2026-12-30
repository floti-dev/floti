//! Who the host's door lets in, with the clock given. What a phone meets
//! there over the network is `tests/it/phones.rs`'s to show.

use floti_protocol::noise::KeyPair;
use jiff::ToSpan;

use super::*;
use crate::platform::private_files::{Native, PrivateFiles};
use crate::testkit::TestDirs;

/// The client that asks for codes, and two connections by the door.
const ASKER: ClientId = ClientId(1);
const FIRST: ClientId = ClientId(2);
const SECOND: ClientId = ClientId(3);

struct World {
    phones: Phones,
    host: PublicKey,
    told: Arc<Mutex<Vec<Vec<AddedPhone>>>>,
    gone: Arc<Mutex<Vec<PublicKey>>>,
    file: PathBuf,
    now: Timestamp,
    _dirs: TestDirs,
}

fn key() -> PublicKey {
    KeyPair::generate().unwrap().public()
}

impl World {
    fn new() -> Self {
        let dirs = TestDirs::new();
        let (told, gone) = (Arc::default(), Arc::default());
        let (file, host) = (dirs.data.join(PHONES_FILE), key());
        Self {
            phones: load(&file, host, &told, &gone),
            host,
            told,
            gone,
            file,
            now: "2027-01-01T12:00:00Z".parse().unwrap(),
            _dirs: dirs,
        }
    }

    /// The same host started again.
    fn restart(&mut self) {
        self.phones = load(&self.file, self.host, &self.told, &self.gone);
    }

    fn step(&mut self, seconds: i64) {
        self.now += seconds.seconds();
    }

    fn code(&self) -> Secret {
        let asked = self.phones.ask(ASKER);
        self.phones.show(asked, self.now).unwrap().unwrap().0
    }

    fn comes(
        &self,
        key: PublicKey,
        secret: Option<&Secret>,
        client: ClientId,
    ) -> Result<Inside, NotLetIn> {
        self.phones.let_in(key, secret, client, self.now)
    }

    /// Why `key` is not let in with `secret`, or `None` when it is.
    fn refused(&self, key: PublicKey, secret: Option<&Secret>) -> Option<NotLetIn> {
        self.comes(key, secret, FIRST).err()
    }

    /// Adds a phone called `name`, and lets it go.
    fn added(&self, name: &str) -> PublicKey {
        let key = key();
        let inside = self.comes(key, Some(&self.code()), FIRST).unwrap();
        inside.naming(name.to_owned())();
        key
    }

    /// The list as it was told last: each phone's name, and whether it is
    /// connected.
    fn listed(&self) -> Vec<(String, bool)> {
        let told = lock(&self.told);
        let last = told.last().cloned().unwrap_or_default();
        last.into_iter().map(|p| (p.name, p.connected)).collect()
    }
}

fn load(
    file: &std::path::Path,
    host: PublicKey,
    told: &Arc<Mutex<Vec<Vec<AddedPhone>>>>,
    gone: &Arc<Mutex<Vec<PublicKey>>>,
) -> Phones {
    let (told, gone) = (Arc::clone(told), Arc::clone(gone));
    Phones::load(
        file.to_owned(),
        host,
        Box::new(move |list| lock(&told).push(list.clone())),
        Box::new(move |key| lock(&gone).push(key)),
    )
}

#[test]
fn a_key_nobody_added_is_refused_and_so_is_the_hosts_own_even_with_a_code() {
    let world = World::new();
    assert_eq!(world.refused(key(), None), Some(NotLetIn::Unknown));
    let guessed = Secret::new([7; 32]);
    assert_eq!(
        world.refused(key(), Some(&guessed)),
        Some(NotLetIn::CodeSpent)
    );
    let code = world.code();
    assert_eq!(
        world.refused(world.host, Some(&code)),
        Some(NotLetIn::Unknown)
    );
    assert!(!world.file.exists());
    assert!(world.listed().is_empty());
    assert_eq!(world.refused(key(), Some(&code)), None, "still unspent");
}

#[test]
fn a_code_adds_one_phone_which_then_needs_none_after_a_restart_too() {
    let mut world = World::new();
    let (code, phone) = (world.code(), key());
    assert_eq!(world.refused(phone, Some(&code)), None);
    assert_eq!(world.refused(key(), Some(&code)), Some(NotLetIn::CodeSpent));
    assert!(Native.owner_only(&world.file).unwrap());

    world.restart();
    assert_eq!(world.refused(phone, None), None);
    // Its code is spent, but it is on the list.
    assert_eq!(world.refused(phone, Some(&code)), None);
    assert_eq!(world.refused(key(), None), Some(NotLetIn::Unknown));
}

#[test]
fn a_code_works_for_ten_minutes_and_not_before_it_was_made() {
    let mut world = World::new();
    let code = world.code();
    world.step(-1);
    assert_eq!(world.refused(key(), Some(&code)), Some(NotLetIn::CodeSpent));
    world.step(1 + 10 * 60);
    assert_eq!(world.refused(key(), Some(&code)), Some(NotLetIn::CodeSpent));
    world.step(-1);
    assert_eq!(world.refused(key(), Some(&code)), None);
}

#[test]
fn a_code_ends_with_its_asker_and_as_another_is_asked_for() {
    let world = World::new();
    let first = world.code();
    let second = world.code();
    assert_eq!(
        world.refused(key(), Some(&first)),
        Some(NotLetIn::CodeSpent)
    );
    world.phones.end(FIRST);
    world.phones.end(ASKER);
    assert_eq!(
        world.refused(key(), Some(&second)),
        Some(NotLetIn::CodeSpent)
    );
    // One still being made as its asker went is never shown.
    let asked = world.phones.ask(ASKER);
    world.phones.end(ASKER);
    assert!(world.phones.show(asked, world.now).unwrap().is_none());
}

#[test]
fn a_phone_that_cannot_be_kept_is_not_let_in_and_its_code_still_works() {
    let world = World::new();
    let code = world.code();
    std::fs::create_dir(&world.file).unwrap();
    assert_eq!(world.refused(key(), Some(&code)), Some(NotLetIn::NotKept));
    std::fs::remove_dir(&world.file).unwrap();
    assert_eq!(world.refused(key(), Some(&code)), None);
}

#[test]
fn a_removed_phones_connections_end_and_it_comes_back_only_with_a_new_code() {
    let world = World::new();
    let (kept, phone) = (world.added("Kept"), world.added("Lost"));
    let mut other = world.comes(kept, None, FIRST).unwrap();
    // One that has said its name and one that has not.
    let mut before = world.comes(phone, None, SECOND).unwrap();
    let mut early = world.comes(phone, None, ClientId(4)).unwrap();
    before.naming("Lost".to_owned())();

    world.phones.remove(&phone.fingerprint()).unwrap();
    assert_eq!(world.listed(), [("Kept".to_owned(), true)]);
    assert_eq!(before.removed().try_recv(), Ok(()));
    assert_eq!(early.removed().try_recv(), Ok(()));
    assert!(other.removed().try_recv().is_err());
    assert_eq!(*lock(&world.gone), [phone]);
    assert_eq!(world.refused(phone, None), Some(NotLetIn::Unknown));
    assert!(world.phones.remove(&phone.fingerprint()).is_err());

    // What it still did as it was told is taken back once it has gone.
    drop(before);
    assert_eq!(*lock(&world.gone), [phone, phone]);
    assert_eq!(world.refused(phone, Some(&world.code())), None);
    drop(early);
    assert_eq!(*lock(&world.gone), [phone, phone], "it was added again");
}

#[test]
fn a_phone_with_an_early_message_is_nobody_until_it_is_let_in_and_its_removal_ends_it() {
    let world = World::new();
    let phone = world.added("Pixel");
    let comes = |one_time: u8, client| {
        let one_time = [one_time; KEY_LEN];
        (world.phones).early(phone, one_time, client, Instant::now())
    };
    let ended = |young: &mut Young| {
        let removed = young.place.removed.as_mut().unwrap();
        removed.try_recv().is_ok()
    };
    let told = lock(&world.told).len();
    drop(comes(1, FIRST).ok().unwrap());
    assert_eq!(comes(1, FIRST).err(), Some(NotLetIn::NotEarly));
    let (first, mut second) = (
        comes(2, FIRST).ok().unwrap(),
        comes(3, SECOND).ok().unwrap(),
    );
    assert_eq!(lock(&world.told).len(), told);
    let mut inside = first.let_in().ok().unwrap();
    assert_eq!(world.listed(), [("Pixel".to_owned(), true)]);
    assert!(!ended(&mut second));

    world.phones.remove(&phone.fingerprint()).unwrap();
    assert_eq!(inside.removed().try_recv(), Ok(()));
    assert!(ended(&mut second));
    assert_eq!(comes(4, FIRST).err(), Some(NotLetIn::Unknown));
    // Adding the phone again does not bring it back.
    assert_eq!(world.refused(phone, Some(&world.code())), None);
    assert_eq!(second.let_in().err(), Some(NotLetIn::Unknown));
}

#[test]
fn work_for_an_early_message_holds_its_place_when_the_connection_has_gone() {
    let world = World::new();
    let phone = world.added("Pixel");
    let comes = |number: usize| {
        let one_time = [u8::try_from(number).unwrap(); KEY_LEN];
        (world.phones).early(phone, one_time, FIRST, Instant::now())
    };
    let mut work: Vec<_> = (0..UNPROVEN_MAX)
        .map(|number| comes(number).ok().unwrap().reading())
        .collect();
    assert_eq!(comes(100).err(), Some(NotLetIn::NotEarly));
    work.pop();
    assert!(comes(100).is_ok(), "it was not taken for a copy");
}

#[test]
fn a_new_phone_is_listed_once_it_is_named_and_by_a_plain_one_if_it_never_is() {
    let mut world = World::new();
    let inside = world.comes(key(), Some(&world.code()), FIRST).unwrap();
    assert!(world.listed().is_empty());
    inside.naming("  Pixel  ".to_owned())();
    assert_eq!(world.listed(), [("Pixel".to_owned(), true)]);
    drop(inside);
    assert_eq!(world.listed(), [("Pixel".to_owned(), false)]);

    drop(world.comes(key(), Some(&world.code()), FIRST).unwrap());
    let both = [("Pixel".to_owned(), false), ("Phone".to_owned(), false)];
    assert_eq!(world.listed(), both);
    world.restart();
    assert_eq!(world.listed(), both);
}

#[test]
fn a_phone_that_comes_with_a_code_again_is_added_again_under_its_name() {
    let mut world = World::new();
    let phone = world.added("Pixel");
    let first = lock(&world.told).last().unwrap()[0].clone();
    world.step(60);
    let code = world.code();
    let _inside = world.comes(phone, Some(&code), FIRST).unwrap();
    let again = lock(&world.told).last().unwrap().clone();
    assert_eq!(again.len(), 1);
    assert_eq!((&again[0].id, &again[0].name), (&first.id, &first.name));
    assert_ne!(again[0].added_at, first.added_at);
    assert_eq!(world.refused(key(), Some(&code)), Some(NotLetIn::CodeSpent));
}

#[test]
fn a_file_that_is_no_list_lets_nobody_in() {
    let mut world = World::new();
    let phone = world.added("Pixel");
    std::fs::write(&world.file, b"[{}]").unwrap();
    world.restart();
    assert_eq!(world.refused(phone, None), Some(NotLetIn::Unknown));
}
