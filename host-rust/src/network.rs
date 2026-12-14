//! Reserve the complete discovery, TLS and RTSP listener group before switching generations.
use super::Transport;
use serde::{Deserialize, Serialize};
use std::{
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener},
    sync::Arc,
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
