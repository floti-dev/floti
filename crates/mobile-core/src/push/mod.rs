//! The phone's half of [`floti_protocol::push`]: what a host sent through the
//! phone's push service, and what a person answers from its notification. The
//! app's Kotlin calls it, on a phone where neither the app nor its JavaScript
//! may be running.
//!
//! - [`open`] opens a message and says what becomes of its session's
//!   notification. It is `floti-push-open`'s, which an iPhone's extension
//!   links without the rest of this crate.
//! - [`send`] carries an answer to the host, over the app's connection where
//!   it has one and otherwise over one of its own, which starts no host.
//!
//! Nothing here logs: a message and an answer are the person's, and an address
//! is a secret.

mod sending;

use floti_protocol::channels::push::PushAddress;
use floti_protocol::noise::{KeyPair, NoiseError};
use serde::Deserialize;

use crate::connection::{ConnectOptions, LastWay, Pins, Reach};
use crate::door::Door;
use crate::route::Route;

pub use floti_push_open::{Keys, Note, Told, open};
pub use sending::{Ask, Outcome, send};

/// What the phone keeps for its notifications while the switch is on: what the
/// logins take, the hosts, and the key and address messages come to. The app's
/// Kotlin keeps it sealed and hands it over as JSON.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub ssh_public_point: Vec<u8>,
    pub device_key: Vec<u8>,
    pub capabilities: Vec<String>,
    #[serde(deserialize_with = "floti_push_open::each_readable")]
    pub hosts: Vec<Host>,
    /// The private half of the pair made for messages alone.
    pub message_key: Vec<u8>,
    /// `None` until the push service has given one.
    #[serde(default)]
    pub address: Option<PushAddress>,
}

/// A host the app has connected to before, so its keys are known.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Host {
    pub id: String,
    pub name: String,
    pub floti_host_key: String,
    #[serde(flatten)]
    pub way: Way,
}

/// How it is reached, by the fields it has.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub enum Way {
    /// By its own door. It was let in there, so it needs no code's secret.
    Door { door: Door },
    Ssh {
        host: String,
        port: u16,
        user: String,
        ssh_host_key: String,
        floti_path: Option<String>,
        #[serde(default)]
        route: Option<Route>,
    },
}

impl Kept {
    fn message_pair(&self) -> Result<KeyPair, NoiseError> {
        floti_push_open::message_pair(&self.message_key)
    }

    /// What connects to `host`, kept from the app: it is over with the answer.
    fn options(&self, host: &Host) -> ConnectOptions {
        let (reach, ssh_host_key) = match host.way.clone() {
            Way::Door { door } => (Reach::Door { door, secret: None }, None),
            Way::Ssh {
                host,
                port,
                user,
                ssh_host_key,
                floti_path,
                route,
            } => {
                let reach = Reach::Ssh {
                    host,
                    port,
                    user,
                    public_point: self.ssh_public_point.clone(),
                    floti_path,
                    route,
                };
                (reach, Some(ssh_host_key))
            }
        };
        ConnectOptions {
            reach,
            device_key: self.device_key.clone(),
            device_name: None,
            capabilities: self.capabilities.clone(),
            pins: Pins {
                ssh_host_key,
                floti_host_key: Some(host.floti_host_key.clone()),
                takes_early: false,
            },
            host_id: None,
            last: LastWay::default(),
        }
    }
}

/// A new pair for messages alone: its private half, then its public one.
pub fn new_key() -> Result<Vec<u8>, NoiseError> {
    let pair = KeyPair::generate()?;
    let public = pair.public();
    Ok([*pair.private().expose_secret(), *public.as_bytes()].concat())
}

#[cfg(test)]
mod tests {
    use floti_protocol::noise::KEY_LEN;
    use serde_json::{Value, json};

    use super::*;

    /// What a phone with these hosts keeps, by their keys.
    fn kept(message_key: &[u8], hosts: &[(&str, &str)]) -> Kept {
        let hosts: Vec<Value> = hosts.iter().map(|(id, key)| host(id, key)).collect();
        serde_json::from_value(json!({
            "sshPublicPoint": [4], "deviceKey": [7], "capabilities": ["terminal"],
            "hosts": hosts, "messageKey": message_key,
        }))
        .unwrap()
    }

    fn host(id: &str, key: &str) -> Value {
        json!({
            "id": id, "name": format!("{id}'s name"), "host": "studio.example", "port": 22,
            "user": "dev", "sshHostKey": "ssh", "flotiHostKey": key, "flotiPath": null,
        })
    }

    /// The ids of the hosts read out of what is kept, for connecting and for
    /// opening a message alike, and what the phone connects with.
    fn read(hosts: Value) -> (Vec<String>, Vec<ConnectOptions>) {
        let kept = json!({
            "sshPublicPoint": [4], "deviceKey": [7], "capabilities": ["terminal"],
            "hosts": hosts, "messageKey": [1],
        });
        let keys: Keys = serde_json::from_value(kept.clone()).unwrap();
        let kept: Kept = serde_json::from_value(kept).unwrap();
        let ids: Vec<_> = kept.hosts.iter().map(|host| host.id.clone()).collect();
        let known = keys.hosts.iter().filter(|host| ids.contains(&host.id));
        assert_eq!(known.count(), ids.len());
        let options = kept.hosts.iter().map(|host| kept.options(host));
        let options = options.collect();
        (ids, options)
    }

    #[test]
    fn a_host_is_reached_by_the_address_from_anywhere_it_was_handed_over_with() {
        let route = json!({ "key": "aa", "secret": "bb", "relays": ["https://relay.example"] });
        let mut studio = host("studio", "k");
        studio["route"] = route.clone();
        let (_, options) = read(json!([studio, host("laptop", "k")]));
        let routes = options.into_iter().map(|options| match options.reach {
            Reach::Ssh { route, .. } => route,
            Reach::Door { .. } => panic!("it is reached over SSH"),
        });
        let routes: Vec<_> = routes.collect();
        assert_eq!(routes, [serde_json::from_value(route).unwrap(), None]);
    }

    #[test]
    fn hosts_of_either_kind_are_read_each_by_itself() {
        let door = json!({ "endpoint": "ab", "relays": [] });
        let (ids, options) = read(json!([
            { "id": "den", "name": "den", "flotiHostKey": "k", "door": door },
            { "id": "attic", "name": "attic", "flotiHostKey": "k", "carrierPigeon": {} },
            7,
            host("studio", "k"),
        ]));
        assert_eq!(ids, ["den", "studio"]);
        let [den, studio] = &options[..] else {
            panic!("two are read");
        };
        let door: Door = serde_json::from_value(door).unwrap();
        assert!(matches!(&den.reach, Reach::Door { door: to, secret: None } if *to == door));
        assert_eq!(den.pins.floti_host_key.as_deref(), Some("k"));
        assert_eq!(den.pins.ssh_host_key, None);
        assert!(matches!(&studio.reach, Reach::Ssh { host, .. } if host == "studio.example"));
        assert_eq!(studio.pins.ssh_host_key.as_deref(), Some("ssh"));
    }

    #[test]
    fn what_opens_a_message_is_read_out_of_what_is_kept() {
        let kept = json!({
            "sshPublicPoint": [4], "deviceKey": [7], "capabilities": ["terminal"],
            "hosts": [host("studio", "k")], "messageKey": [1, 2],
        });
        let keys: Keys = serde_json::from_value(kept).unwrap();
        assert_eq!(keys.message_key, [1, 2]);
        let studio = floti_push_open::Host {
            id: "studio".to_owned(),
            name: "studio's name".to_owned(),
            floti_host_key: "k".to_owned(),
        };
        assert_eq!(keys.hosts, [studio]);
    }

    #[test]
    fn a_new_key_is_both_halves_of_a_pair() {
        let key = new_key().unwrap();
        let (private, public) = key.split_at(KEY_LEN);
        let pair = kept(private, &[]).message_pair().unwrap();
        assert_eq!(pair.public().as_bytes().as_slice(), public);
        assert!(kept(&[1, 2], &[]).message_pair().is_err());
    }
}
