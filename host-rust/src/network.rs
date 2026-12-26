// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Reserve the complete discovery, TLS and RTSP listener group before switching generations.
use super::Transport;
use serde::{Deserialize, Serialize};
use std::{
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, UdpSocket},
    sync::{Arc, OnceLock},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Network {
    pub address_family: String,
    pub bind_address: String,
    /// Zero follows the port passed by the installer or the operator.
    pub port: u16,
    /// Loopback media policy. The established Rust default requires encrypted media.
    pub lan_encryption_mode: u8,
}
impl Default for Network {
    fn default() -> Self {
        Self {
            address_family: "ipv4".into(),
            bind_address: String::new(),
            port: 0,
            lan_encryption_mode: 2,
        }
    }
}
impl Network {
    pub fn valid(&self) -> bool {
        matches!(self.address_family.as_str(), "ipv4" | "both")
            && self.lan_encryption_mode <= 2
            && (self.port == 0 || (1029..=65514).contains(&self.port))
            && (self.bind_address.is_empty()
                || self.bind_address.parse::<IpAddr>().is_ok_and(|ip| {
                    ip.is_loopback() && (ip.is_ipv4() || self.address_family == "both")
                }))
    }
    pub fn addresses(&self) -> io::Result<Vec<IpAddr>> {
        if !self.valid() {
            return Err(io::Error::other(
                "Choose loopback addresses and a valid port.",
            ));
        }
        if !self.bind_address.is_empty() {
            return Ok(vec![self.bind_address.parse().map_err(io::Error::other)?]);
        }
        let mut list = vec![IpAddr::V4(Ipv4Addr::LOCALHOST)];
        if self.address_family == "both" {
            list.push(IpAddr::V6(Ipv6Addr::LOCALHOST));
        }
        Ok(list)
    }
    pub fn base(&self, launcher: u16) -> u16 {
        if self.port == 0 { launcher } else { self.port }
    }
}
/// Select the private local address and the only accepted peer for a non-web fixture run.
///
/// Without any fixture variable this is loopback to loopback. `SUNSHINE_SSH_FIXTURE=1` derives both
/// endpoints from `SSH_CONNECTION`. `SUNSHINE_LAN_FIXTURE=LOCAL,PEER` is the explicit nondefault LAN
/// test mode: both are literal private IPv4 addresses, they differ, and the base port is a high
/// temporary port. The local address is verified when its listeners bind, which fails unless a
/// Windows interface owns it.
pub fn fixture_endpoints(
    ssh_mode: Option<&str>,
    ssh_connection: Option<&str>,
    lan: Option<&str>,
    port: u16,
) -> io::Result<(Ipv4Addr, Ipv4Addr)> {
    let private = |s: &str| {
        s.trim()
            .parse::<Ipv4Addr>()
            .ok()
            .filter(|ip| ip.is_private())
            .ok_or(io::Error::other("expected private fixture endpoints"))
    };
    match (ssh_mode, lan) {
        (None, None) => Ok((Ipv4Addr::LOCALHOST, Ipv4Addr::LOCALHOST)),
        (Some("1"), None) => {
            let connection = ssh_connection.ok_or(io::Error::other("missing SSH connection"))?;
            let fields = connection.split_whitespace().collect::<Vec<_>>();
            let [remote, _, local, _] = fields.as_slice() else {
                return Err(io::Error::other("invalid SSH connection"));
            };
            Ok((private(local)?, private(remote)?))
        }
        (None, Some(pair)) => {
            let (local, peer) = pair
                .split_once(',')
                .ok_or(io::Error::other("expected LOCAL,PEER"))?;
            let (local, peer) = (private(local)?, private(peer)?);
            if local == peer || !(40000..=65514).contains(&port) {
                return Err(io::Error::other("invalid LAN fixture configuration"));
            }
            Ok((local, peer))
        }
        _ => Err(io::Error::other("invalid fixture configuration")),
    }
}
static FIXED_UDP: OnceLock<[u16; 3]> = OnceLock::new();
/// Fixed audio, video and control UDP ports (base+11, +9, +10) for the single-peer LAN fixture.
pub fn fixture_udp_ports(base: u16) -> [u16; 3] {
    [base + 11, base + 9, base + 10]
}
/// Pin media sockets to the fixture ports for this process. Only the LAN fixture calls this.
pub fn pin_udp_ports(base: u16) {
    let _ = FIXED_UDP.set(fixture_udp_ports(base));
}
/// Return the pinned ports, or `None` for the ephemeral baseline behaviour.
pub fn pinned_udp_ports() -> Option<[u16; 3]> {
    FIXED_UDP.get().copied()
}
/// Bind the three media sockets. Any failure drops the sockets already bound, so nothing leaks and a
/// later attempt can retry once the conflicting owner is gone.
pub fn bind_udp(ip: IpAddr, ports: Option<[u16; 3]>) -> io::Result<[UdpSocket; 3]> {
    let ports = ports.unwrap_or([0; 3]);
    Ok([
        UdpSocket::bind((ip, ports[0]))?,
        UdpSocket::bind((ip, ports[1]))?,
        UdpSocket::bind((ip, ports[2]))?,
    ])
}
pub type Listeners = Vec<(Arc<TcpListener>, Transport)>;
/// Reuse already-owned sockets. A failed reservation drops only the newly acquired sockets.
pub fn reserve(active: &Listeners, ips: &[IpAddr], base: u16) -> io::Result<Listeners> {
    let mut listeners = Vec::new();
    for &ip in ips {
        for (port, kind) in [
            (base, Transport::Http),
            (base - 5, Transport::Tls),
            (base + 21, Transport::Rtsp),
        ] {
            let addr = SocketAddr::new(ip, port);
            let sock = if let Some((sock, _)) = active
                .iter()
                .find(|(s, _)| s.local_addr().ok() == Some(addr))
            {
                sock.clone()
            } else {
                let sock = TcpListener::bind(addr)?;
                sock.set_nonblocking(true)?;
                Arc::new(sock)
            };
            listeners.push((sock, kind));
        }
    }
    Ok(listeners)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_endpoints_accept_only_explicit_private_pairs() {
        let lo = Ipv4Addr::LOCALHOST;
        assert_eq!(fixture_endpoints(None, None, None, 1029).unwrap(), (lo, lo));
        let ssh = Some("10.0.0.2 5000 10.0.0.1 22");
        assert_eq!(
            fixture_endpoints(Some("1"), ssh, None, 1029).unwrap(),
            ("10.0.0.1".parse().unwrap(), "10.0.0.2".parse().unwrap())
        );
        for bad in [None, Some("10.0.0.2 5000 8.8.8.8 22"), Some("10.0.0.2")] {
            assert!(fixture_endpoints(Some("1"), bad, None, 1029).is_err());
        }
        assert!(fixture_endpoints(Some("2"), ssh, None, 1029).is_err());
        let lan = Some("192.168.0.9,192.168.0.20");
        assert_eq!(
            fixture_endpoints(None, None, lan, 47989).unwrap(),
            (
                "192.168.0.9".parse().unwrap(),
                "192.168.0.20".parse().unwrap()
            )
        );
        assert!(fixture_endpoints(Some("1"), ssh, lan, 47989).is_err());
        for bad in [
            "192.168.0.9",
            "192.168.0.9,192.168.0.9",
            "192.168.0.9,0.0.0.0",
            "127.0.0.1,192.168.0.20",
            "192.168.0.9,8.8.8.8",
            "192.168.0.9,192.168.0.0/24",
            "::1,192.168.0.20",
        ] {
            assert!(
                fixture_endpoints(None, None, Some(bad), 47989).is_err(),
                "{bad}"
            );
        }
        assert!(fixture_endpoints(None, None, lan, 39999).is_err());
    }

    #[test]
    fn fixture_udp_ports_are_bounded_and_retry_after_failed_bind() {
        assert_eq!(fixture_udp_ports(45000), [45011, 45009, 45010]);
        assert_eq!(fixture_udp_ports(65514), [65525, 65523, 65524]);
        let lo = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let free = bind_udp(lo, None).unwrap();
        assert!(free.iter().all(|s| s.local_addr().unwrap().port() != 0));
        let ports = [0, 1, 2].map(|i| free[i].local_addr().unwrap().port());
        drop(free);
        let held = UdpSocket::bind((lo, ports[2])).unwrap();
        assert!(bind_udp(lo, Some(ports)).is_err());
        drop(held);
        let again = bind_udp(lo, Some(ports)).unwrap();
        assert_eq!(again[1].local_addr().unwrap().port(), ports[1]);
        drop(again);
        assert!(bind_udp(lo, Some(ports)).is_ok());
        // Pinning is process-global and covered by the LAN fixture run, so unit tests stay ephemeral.
        assert_eq!(pinned_udp_ports(), None);
    }

    #[test]
    fn listener_preferences_validate_before_reserving() {
        let mut network = Network::default();
        assert_eq!(network.base(40000), 40000);
        for port in [1, 1028, 65515, 65535] {
            network.port = port;
            assert!(network.addresses().is_err());
        }
        for port in [1029, 65514] {
            network.port = port;
            assert_eq!(network.base(40000), port);
            assert!(network.valid());
        }
        for ip in ["0.0.0.0", "::", "192.0.2.1", "localhost", "::1"] {
            network.bind_address = ip.into();
            assert!(network.addresses().is_err());
        }
        network.address_family = "both".into();
        assert_eq!(
            network.addresses().unwrap(),
            [IpAddr::V6(Ipv6Addr::LOCALHOST)]
        );
        network.bind_address.clear();
        assert_eq!(network.addresses().unwrap().len(), 2);
        network.address_family = "unknown".into();
        assert!(network.addresses().is_err());
    }
}
