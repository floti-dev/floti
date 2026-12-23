//! What somebody who has connected must do before anything is done for them,
//! over any stream, so the rules hold without a network.

use std::future::Future;
use std::io;

use floti_protocol::channels::route::{HostWire, RouteWire};
use floti_protocol::phone_code::CODE_SECRET_LEN;
use subtle::ConstantTimeEq;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, copy_bidirectional};
use tokio::time::{Instant, timeout, timeout_at};
use zeroize::{Zeroize, Zeroizing};

use super::SSH_WAIT;

/// Whether `stream` opens with `secret`, by `deadline`. Nothing past it is
/// read, and nothing is answered.
pub async fn proves<S>(
    stream: &mut S,
    secret: &[u8; RouteWire::SECRET_LEN],
    deadline: Instant,
) -> bool
where
    S: AsyncRead + Unpin,
{
    let mut said = [0; RouteWire::SECRET_LEN];
    let read = timeout_at(deadline, stream.read_exact(&mut said)).await;
    let same = bool::from(said.ct_eq(secret));
    said.zeroize();
    matches!(read, Ok(Ok(_))) && same
}

/// Who somebody at the host's own door says they are, before the handshake
/// that proves it.
#[derive(PartialEq, Eq)]
pub enum Caller {
    /// A phone the host is to know, or one with the secret of a code.
    Phone(Option<Zeroizing<[u8; CODE_SECRET_LEN]>>),
    /// Nothing a phone says.
    Stranger,
    /// They went, or had not said it by the deadline.
    Silent,
}

/// What `stream` opens with at the host's own door, by `deadline`. Nothing
/// past it is read, and nothing is answered.
pub async fn caller<S>(stream: &mut S, deadline: Instant) -> Caller
where
    S: AsyncRead + Unpin,
{
    let said = async {
        Ok::<_, io::Error>(match stream.read_u8().await? {
            HostWire::KNOWN => Caller::Phone(None),
            HostWire::CODE => {
                let mut secret = Zeroizing::new([0; CODE_SECRET_LEN]);
                stream.read_exact(&mut *secret).await?;
                Caller::Phone(Some(secret))
            }
            _ => Caller::Stranger,
        })
    };
    match timeout_at(deadline, said).await {
        Ok(Ok(caller)) => caller,
        _ => Caller::Silent,
    }
}

/// Passes `stream` on to the connection `ssh` makes, once that is made, until
/// both ways have ended or one of them breaks. Answers whether it was made.
pub async fn pass<S, C>(stream: &mut S, ssh: impl Future<Output = io::Result<C>>) -> bool
where
    S: AsyncRead + AsyncWrite + Unpin,
    C: AsyncRead + AsyncWrite + Unpin,
{
    let Ok(Ok(mut ssh)) = timeout(SSH_WAIT, ssh).await else {
        return false;
    };
    if stream.write_all(&[RouteWire::OPEN]).await.is_ok() {
        // How it ended is SSH's to say to its two ends.
        let _ = copy_bidirectional(stream, &mut ssh).await;
    }
    true
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::io::{DuplexStream, duplex};

    use super::*;

    const SECRET: [u8; 32] = [7; 32];
    const DEADLINE: Duration = Duration::from_secs(10);

    fn deadline() -> Instant {
        Instant::now() + DEADLINE
    }

    #[tokio::test]
    async fn the_secret_is_taken_and_nothing_past_it() {
        let (mut phone, mut host) = duplex(256);
        phone.write_all(&SECRET).await.unwrap();
        phone.write_all(b"SSH-2.0-phone").await.unwrap();
        assert!(proves(&mut host, &SECRET, deadline()).await);
        let mut rest = [0; 13];
        host.read_exact(&mut rest).await.unwrap();
        assert_eq!(&rest, b"SSH-2.0-phone");
    }

    #[tokio::test(start_paused = true)]
    async fn a_phone_at_the_hosts_door_says_whether_it_has_a_code_and_nothing_past_it_is_read() {
        let coded = [&[HostWire::CODE][..], &SECRET].concat();
        for (said, meant) in [
            (&[HostWire::KNOWN][..], Caller::Phone(None)),
            (&coded, Caller::Phone(Some(Zeroizing::new(SECRET)))),
            (b"SSH-2.0-phone", Caller::Stranger),
        ] {
            let (mut phone, mut host) = duplex(256);
            phone.write_all(said).await.unwrap();
            phone.write_all(b"noise").await.unwrap();
            let heard = caller(&mut host, deadline()).await;
            let stranger = heard == Caller::Stranger;
            assert!(heard == meant, "{said:?}");
            if !stranger {
                let mut rest = [0; 5];
                host.read_exact(&mut rest).await.unwrap();
                assert_eq!(&rest, b"noise");
            }
        }
        // One who breaks off, and one who waits.
        let (mut phone, mut host) = duplex(256);
        phone.write_all(&coded[..20]).await.unwrap();
        let started = Instant::now();
        assert!(caller(&mut host, deadline()).await == Caller::Silent);
        assert_eq!(started.elapsed(), DEADLINE);
        drop(phone);
        assert!(caller(&mut host, deadline()).await == Caller::Silent);
    }

    #[tokio::test]
    async fn a_wrong_or_broken_off_secret_is_refused_with_no_byte_answered() {
        let nearly = {
            let mut secret = SECRET;
            secret[31] ^= 1;
            secret
        };
        for said in [&nearly[..], &SECRET[..31], b""] {
            let (mut phone, mut host) = duplex(256);
            phone.write_all(said).await.unwrap();
            phone.shutdown().await.unwrap();
            assert!(!proves(&mut host, &SECRET, deadline()).await);
            drop(host);
            let mut answered = Vec::new();
            phone.read_to_end(&mut answered).await.unwrap();
            assert!(answered.is_empty());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_secret_that_does_not_come_in_time_is_refused() {
        let (mut phone, mut host) = duplex(256);
        phone.write_all(&SECRET[..31]).await.unwrap();
        let began = Instant::now();
        assert!(!proves(&mut host, &SECRET, deadline()).await);
        assert_eq!(began.elapsed(), DEADLINE);
    }

    #[tokio::test]
    async fn what_is_proven_is_told_ssh_has_it_and_then_carried_both_ways() {
        let (mut phone, mut host) = duplex(256);
        let (mut sshd, ssh) = duplex(256);
        let passing = tokio::spawn(async move { pass(&mut host, async { Ok(ssh) }).await });
        assert_eq!(phone.read_u8().await.unwrap(), RouteWire::OPEN);
        phone.write_all(b"to sshd").await.unwrap();
        sshd.write_all(b"to the phone").await.unwrap();
        let (mut up, mut down) = ([0; 7], [0; 12]);
        sshd.read_exact(&mut up).await.unwrap();
        phone.read_exact(&mut down).await.unwrap();
        assert_eq!((&up, &down), (b"to sshd", b"to the phone"));
        drop((phone, sshd));
        assert!(passing.await.unwrap());
    }

    #[tokio::test(start_paused = true)]
    async fn an_ssh_server_that_refuses_or_says_nothing_is_not_passed_to() {
        let (_phone, mut host) = duplex(256);
        let refuses = async { Err::<DuplexStream, _>(io::ErrorKind::ConnectionRefused.into()) };
        assert!(!pass(&mut host, refuses).await);
        let silent = std::future::pending::<io::Result<DuplexStream>>();
        assert!(!pass(&mut host, silent).await);
    }
}
