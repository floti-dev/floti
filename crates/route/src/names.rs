//! Names looked up as every other program on the device does, by the system.

use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::pin::Pin;

use iroh::dns::{BoxIter, DnsError, DnsResolver, Resolver, TxtRecordData};

#[derive(Debug)]
struct SystemNames;

type Answer<T> = Pin<Box<dyn Future<Output = Result<BoxIter<T>, DnsError>> + Send>>;

pub fn system() -> DnsResolver {
    DnsResolver::custom(SystemNames)
}

/// The addresses of `host` that `pick` takes. A name that cannot be looked up
/// now has none.
fn look_up<T: Send + 'static>(host: String, pick: fn(IpAddr) -> Option<T>) -> Answer<T> {
    Box::pin(async move {
        // A relay's name ends in the root's dot, which Android does not take.
        let found = tokio::net::lookup_host((host.trim_end_matches('.'), 0)).await;
        let picked: Vec<T> = found
            .into_iter()
            .flatten()
            .filter_map(|address| pick(address.ip()))
            .collect();
        Ok(Box::new(picked.into_iter()) as BoxIter<T>)
    })
}

impl Resolver for SystemNames {
    fn lookup_ipv4(&self, host: String) -> Answer<Ipv4Addr> {
        look_up(host, |ip| match ip {
            IpAddr::V4(ip) => Some(ip),
            IpAddr::V6(_) => None,
        })
    }

    fn lookup_ipv6(&self, host: String) -> Answer<Ipv6Addr> {
        look_up(host, |ip| match ip {
            IpAddr::V6(ip) => Some(ip),
            IpAddr::V4(_) => None,
        })
    }

    /// Nothing here needs one.
    fn lookup_txt(&self, _host: String) -> Answer<TxtRecordData> {
        Box::pin(async { Ok(Box::new(std::iter::empty()) as BoxIter<TxtRecordData>) })
    }

    fn clear_cache(&self) {}

    fn reset(&self) -> Box<dyn Resolver> {
        Box::new(SystemNames)
    }
}
