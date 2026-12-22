//! The phone's key added with a password. What adds it runs for real, in this
//! OS's shell, on folders of the test's own.

use std::path::Path;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake};

use floti_host::testkit::TestDirs;
use floti_mobile_core::authorized_keys::{DONE, KeyLine, Script, script, windows};
use floti_mobile_core::{AddKeyError, AddKeyOptions, ConnectError, Pins, add_key, authorized_key};
use russh::keys::{HashAlg, PublicKey};
use tokio::io::AsyncWriteExt;

use super::Phone;
use super::support::{
    PASSWORD, SignIn, World, administrators_keys, in_shell, isolated_env, read_keys, user_keys,
};

const COMMENT: &str = "test phone";

/// How PAM asks: once more, for nothing, after the right password.
const PAM: SignIn = SignIn::Asks(&[&[("Password: ", false)], &[]]);

/// One that never stops asking for nothing.
const ENDLESS: &[&[(&str, bool)]] = &[NOTHING; 9];
const NOTHING: &[(&str, bool)] = &[];

/// Runs `future` as the app does: polled on a thread with no async runtime.
async fn polled_by_javascript<T: Send + 'static>(
    future: impl Future<Output = T> + Send + 'static,
) -> T {
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let (done, waiting) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let waker = Unpark(std::thread::current());
        let waker = Arc::new(waker).into();
        let mut context = Context::from_waker(&waker);
        let mut future = pin!(future);
        loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(value) => return done.send(value).ok(),
                Poll::Pending => std::thread::park(),
            }
        }
    });
    waiting.await.expect("it is not left without an answer")
}

impl Phone {
    /// Has `password` add the phone's key to `world`, held to `server_key`.
    async fn add_key(
        &self,
        world: &World,
        server_key: &PublicKey,
        password: &str,
    ) -> Result<(), AddKeyError> {
        let options = AddKeyOptions {
            host: "127.0.0.1".to_owned(),
            port: world.ssh().port(),
            user: "me".to_owned(),
            ssh_host_key: server_key.to_openssh().unwrap(),
            ssh_public_point: self.public_point(),
            comment: COMMENT.to_owned(),
        };
        polled_by_javascript(add_key(options, password.to_owned())).await
    }

    fn line(&self) -> String {
        authorized_key(&self.public_point(), COMMENT).unwrap()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_phone_lets_itself_in_with_the_password_and_connects_by_its_key() {
    let world = World::start(0).await;
    for (seed, sign_in) in [(1, SignIn::Password { enough: true }), (2, PAM)] {
        let phone = Phone::new(seed);
        world.ssh().signs_in(sign_in);
        let refused = phone.connect(&world, Pins::default()).await.err();
        let Some(ConnectError::SshKeyRefused { host_key, .. }) = refused else {
            panic!("{refused:?}");
        };
        let server_key = host_key.parse().unwrap();
        // The second time finds the key there.
        let [home, program_data] = world.key_folders();
        let mut held = String::new();
        for _ in 0..2 {
            phone.add_key(&world, &server_key, PASSWORD).await.unwrap();
            // It lets this process at the administrators' keys again, as an
            // administrator's login on Windows is and a test may not be.
            held = read_keys(&user_keys(&home)) + &read_keys(&administrators_keys(&program_data));
        }
        assert_eq!(world.ssh().passwords_given(), [PASSWORD; 2]);
        let pins = Pins {
            ssh_host_key: Some(host_key),
            floti_host_key: None,
        };
        let (connection, _) = phone.connect(&world, pins).await.unwrap();
        connection.close().await;
        assert_eq!(held.matches(&phone.line()).count(), 1, "{held}");
    }
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_is_told_from_a_server_that_takes_none() {
    let world = World::start(0).await;
    let phone = Phone::new(1);
    let at = || "127.0.0.1".to_owned();
    let wrong = || AddKeyError::WrongPassword { at: at() };
    let none = || AddKeyError::NoPassword { at: at() };
    let cases: [(SignIn, &str, AddKeyError, usize); 8] = [
        (SignIn::Password { enough: true }, "wrong", wrong(), 1),
        (PAM, "wrong", wrong(), 1),
        (SignIn::KeysOnly, PASSWORD, none(), 0),
        (SignIn::Password { enough: false }, PASSWORD, none(), 1),
        // A second factor, after the password and beside it.
        (
            SignIn::Asks(&[&[("Password: ", false)], &[("Code: ", false)]]),
            PASSWORD,
            none(),
            1,
        ),
        (
            SignIn::Asks(&[&[("Password: ", false), ("Code: ", false)]]),
            PASSWORD,
            none(),
            0,
        ),
        // What is typed would be seen, so it is no password.
        (SignIn::Asks(&[&[("Name: ", true)]]), PASSWORD, none(), 0),
        (SignIn::Asks(ENDLESS), PASSWORD, none(), 0),
    ];
    for (sign_in, password, expected, sent) in cases {
        world.ssh().signs_in(sign_in);
        let refused = phone.add_key(&world, world.ssh().key(), password).await;
        assert_eq!(refused, Err(expected), "{sign_in:?}");
        assert_eq!(world.ssh().passwords_given().len(), sent, "{sign_in:?}");
    }
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_with_another_key_is_sent_no_password() {
    let world = World::start(0).await;
    world.ssh().signs_in(SignIn::Password { enough: true });
    let other: PublicKey = Phone::new(3).line().parse().unwrap();
    let fingerprint = |key: &PublicKey| key.fingerprint(HashAlg::Sha256).to_string();
    let refused = Phone::new(1).add_key(&world, &other, PASSWORD).await;
    assert_eq!(
        refused,
        Err(AddKeyError::NotConnected {
            error: ConnectError::SshHostKeyChanged {
                at: "127.0.0.1".to_owned(),
                pinned: fingerprint(&other),
                offered: fingerprint(world.ssh().key()),
            }
        })
    );
    assert!(world.ssh().passwords_given().is_empty());
    world.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_that_cannot_be_written_says_why() {
    let world = World::start(0).await;
    world.ssh().signs_in(SignIn::Password { enough: true });
    // A file where the folder for the keys would be.
    let [home, program_data] = world.key_folders();
    std::fs::create_dir_all(&program_data).unwrap();
    for folder in [home.join(".ssh"), program_data.join("ssh")] {
        std::fs::write(folder, "").unwrap();
    }
    let refused = Phone::new(1)
        .add_key(&world, world.ssh().key(), PASSWORD)
        .await;
    let Err(AddKeyError::NotAdded { reason, .. }) = refused else {
        panic!("{refused:?}");
    };
    // The words are the computer's own, which differ from one to the next.
    assert!(!reason.trim().is_empty());
    assert!(!reason.contains(PASSWORD), "{reason}");
    world.stop().await;
}

/// Runs `script` as a login does, on the folders under `dirs`.
async fn run(script: &Script, dirs: &TestDirs, program_data: &Path) {
    let mut child = in_shell(&script.line, &isolated_env(dirs), program_data)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(script.input.as_bytes()).await.unwrap();
    drop(input);
    let ended = child.wait_with_output().await.unwrap();
    let said = String::from_utf8_lossy(&ended.stdout);
    assert!(ended.status.success() && said.contains(DONE), "{ended:?}");
}

#[tokio::test]
async fn what_the_file_holds_is_kept_and_the_key_is_added_once() {
    let line = Phone::new(1).line();
    let key = || KeyLine::new(line.parse().unwrap(), COMMENT).unwrap();
    // This OS's script; on Windows for a user, whose groups have no such one,
    // and for an administrator, as everyone is one of Everyone.
    let scripts = if cfg!(windows) {
        vec![
            (windows(&key(), "S-1-5-32-9999"), false),
            (windows(&key(), "S-1-1-0"), true),
        ]
    } else {
        vec![(script(Some("Linux x86_64"), &key()), false)]
    };
    // Another's key with no end to its line, and this one's commented out.
    let before = format!("ssh-ed25519 AAAA other\n# {line}\nssh-ed25519 BBBB last");
    for (script, administrator) in scripts {
        let dirs = TestDirs::new();
        let program_data = dirs.root().join("program data");
        let file = if administrator {
            administrators_keys(&program_data)
        } else {
            user_keys(&dirs.home)
        };
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, &before).unwrap();
        let mut after = Vec::new();
        for _ in 0..2 {
            run(&script, &dirs, &program_data).await;
            if cfg!(windows) {
                only_the_right_ones_open(&file, administrator);
            }
            after.push(read_keys(&file));
        }
        assert_eq!(after[0], after[1]);
        let added = after[0].strip_prefix(&before).expect("it is kept");
        assert_eq!(added.trim(), line);
        assert!(added.starts_with(['\r', '\n']) && added.ends_with('\n'));
        let other = if administrator {
            user_keys(&dirs.home)
        } else {
            administrators_keys(&program_data)
        };
        assert!(!other.exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&file), 0o600);
            assert_eq!(mode(file.parent().unwrap()), 0o700);
        }
    }
}

/// Checks that nothing is let into `file` by its folder, and that only
/// Administrators and SYSTEM may open it, and its user where it is not the
/// administrators'.
fn only_the_right_ones_open(file: &Path, administrators: bool) {
    let saved = file.with_extension("acl");
    let said = std::process::Command::new("icacls")
        .arg(file)
        .arg("/save")
        .arg(&saved)
        .output()
        .unwrap();
    assert!(said.status.success(), "{said:?}");
    let bytes = std::fs::read(saved).unwrap();
    let units: Vec<u16> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    // Without what `read_keys` lets this test in by.
    let acl = String::from_utf16_lossy(&units).replace("(A;;FA;;;WD)", "");
    assert!(acl.contains("D:P") && !acl.contains(";ID;"), "{acl}");
    let mut open: Vec<&str> = acl
        .split('(')
        .skip(1)
        .map(|entry| entry.split(')').next().unwrap())
        .collect();
    for known in ["A;;FA;;;BA", "A;;FA;;;SY"] {
        let at = open.iter().position(|entry| *entry == known);
        open.remove(at.unwrap_or_else(|| panic!("no {known} in {acl}")));
    }
    // The user, by a SID or the short name Windows writes for some.
    let user = usize::from(!administrators);
    assert_eq!(open.len(), user, "{acl}");
    assert!(
        open.iter().all(|entry| entry.starts_with("A;;FA;;;")),
        "{acl}"
    );
}
