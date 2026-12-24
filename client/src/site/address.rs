//! Checks that a visit only goes to the public internet, and never to this
//! computer or its local network.

#[cfg(any(test, feature = "testing"))]
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
#[cfg(any(test, feature = "testing"))]
use std::sync::Arc;

use reqwest::Url;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};

/// The error for a host name that has no public address.
#[derive(Debug, thiserror::Error)]
#[error("the host has no public address")]
struct Hidden;

/// Whether a visit may go to `url`, as far as that is clear before the host
/// name is looked up. IP addresses are checked here, since they are never
/// looked up.
pub fn is_allowed(url: &Url) -> bool {
    let is_web = matches!(url.scheme(), "http" | "https");
    let is_plain = url.username().is_empty() && url.password().is_none();
    let host = url.host_str().unwrap_or_default();
    let number = host.trim_start_matches('[').trim_end_matches(']');
    let is_public = number.parse().map_or(!host.is_empty(), is_public);
    is_web && is_plain && is_public
}

/// Looks up host names and only returns public addresses. The connection uses
/// one of these, so a second lookup can't lead to a private address.
#[derive(Debug, Default)]
pub struct Resolver {
    /// The only host names that resolve in a test.
    #[cfg(any(test, feature = "testing"))]
    only: Option<Arc<HashMap<String, IpAddr>>>,
}

impl Resolver {
    #[cfg(any(test, feature = "testing"))]
    pub fn within(hosts: &[(&str, IpAddr)]) -> Self {
        let hosts = hosts.iter().map(|(name, ip)| ((*name).to_owned(), *ip));
        Self {
            only: Some(Arc::new(hosts.collect())),
        }
    }
}

impl Resolve for Resolver {
    fn resolve(&self, name: Name) -> Resolving {
        #[cfg(any(test, feature = "testing"))]
        if let Some(only) = &self.only {
            let known = only.get(name.as_str()).map(|ip| SocketAddr::new(*ip, 0));
            return Box::pin(async move { addresses(known.into_iter().collect()) });
        }
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
            addresses(found.filter(|it| is_public(it.ip())).collect())
        })
    }
}

fn addresses(found: Vec<SocketAddr>) -> Result<Addrs, Box<dyn std::error::Error + Send + Sync>> {
    if found.is_empty() {
        return Err(Hidden.into());
    }
    Ok(Box::new(found.into_iter()))
}

/// Whether an IP address is on the public internet.
fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let is_reserved = match ip.octets() {
        // The local network ("this network") and loopback.
        [0 | 127, ..] => true,
        // Shared address space for customers of a provider (carrier-grade NAT).
        [100, second, ..] => second & 0b1100_0000 == 64,
        // IETF protocol assignments, and 6to4 relays.
        [192, 0, 0, _] | [192, 88, 99, _] => true,
        // Benchmarks of network devices.
        [198, 18 | 19, ..] => true,
        // Multicast, reserved addresses and broadcast.
        [first, ..] => first >= 224,
    };
    !(is_reserved || ip.is_private() || ip.is_link_local() || ip.is_documentation())
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let [first, second, ..] = ip.segments();
    let [.., a, b, c, d] = ip.octets();
    if ip.segments()[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        // NAT64: a network with only IPv6 reaches IPv4 addresses through these.
        return is_public_v4(Ipv4Addr::new(a, b, c, d));
    }
    if let Some(ip) = ip.to_ipv4_mapped() {
        return is_public_v4(ip);
    }
    let is_given_out = first & 0xe000 == 0x2000;
    let is_special = match first {
        // IETF protocols, which include Teredo tunnels, and documentation.
        0x2001 => second < 0x200 || second == 0xdb8,
        // 6to4: a tunnel to any IPv4 address.
        0x2002 => true,
        0x3fff => second < 0x1000,
        _ => false,
    };
    is_given_out && !is_special
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_addresses_are_reached() {
        for ip in [
            "0.0.0.0",
            "0.1.2.3",
            "10.0.0.1",
            "100.64.0.1",
            "100.127.255.255",
            "127.0.0.1",
            "127.8.9.1",
            "169.254.169.254",
            "172.16.0.1",
            "172.31.255.255",
            "192.0.0.1",
            "192.0.2.1",
            "192.88.99.1",
            "192.168.1.1",
            "198.18.0.1",
            "198.19.255.255",
            "198.51.100.1",
            "203.0.113.1",
            "224.0.0.1",
            "239.255.255.255",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::127.0.0.1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:169.254.169.254",
            "64:ff9b::10.0.0.1",
            "64:ff9b:1::8.8.8.8",
            "100::1",
            "2001::1",
            "2001:db8::1",
            "2002:7f00:1::1",
            "3fff::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "fec0::1",
            "ff02::1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "1.1.1.1",
            "8.8.8.8",
            "100.63.255.255",
            "100.128.0.1",
            "172.15.0.1",
            "172.32.0.1",
            "192.0.1.1",
            "198.17.0.1",
            "223.255.255.255",
            "::ffff:8.8.8.8",
            "64:ff9b::8.8.8.8",
            "2001:4860:4860::8888",
            "2606:4700::1111",
        ] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn an_address_is_of_the_web_and_has_no_secrets() {
        let is_allowed = |url: &str| is_allowed(&Url::parse(url).unwrap());
        for url in [
            "https://a.example/b",
            "http://a.example:8080",
            "http://8.8.8.8",
        ] {
            assert!(is_allowed(url), "{url}");
        }
        for url in [
            "ftp://a.example",
            "file:///etc/hosts",
            "data:text/html,a",
            "https://me@a.example",
            "https://me:key@a.example",
            // All of these lead to this computer or its local network.
            "http://0x7f.1/",
            "http://0177.0.0.1/",
            "http://127.1/",
            "http://2130706433/",
            "http://[::1]/",
            "http://[::ffff:7f00:1]/",
            "http://[fe80::1]/",
        ] {
            assert!(!is_allowed(url), "{url}");
        }
    }

    #[tokio::test]
    async fn a_name_of_this_computer_leads_nowhere() {
        let name = || "localhost".parse::<Name>().unwrap();
        assert!(Resolver::default().resolve(name()).await.is_err());
        let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let within = Resolver::within(&[("a.example", ip)]);
        assert!(within.resolve(name()).await.is_err());
        assert!(within.resolve("a.example".parse().unwrap()).await.is_ok());
    }
}
