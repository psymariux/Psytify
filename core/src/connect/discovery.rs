//! mDNS / DNS-SD advertisement and discovery for LAN Connect (`_psytify._tcp.local.`).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use mdns_sd::{Receiver, ServiceDaemon, ServiceEvent, ServiceInfo};
use uuid::Uuid;

use crate::connect::protocol::{DeviceKind, PROTOCOL_VERSION};

/// DNS-SD service type for Psytify Connect on the local network.
pub const SERVICE_TYPE: &str = "_psytify._tcp.local.";

/// A peer discovered on the local network via mDNS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredPeer {
    pub id: Uuid,
    pub fullname: String,
    pub name: String,
    pub kind: DeviceKind,
    pub addr: SocketAddr,
    pub account_fp: Option<String>,
    pub requires_pin: bool,
}

/// Raw TXT fields parsed from an mDNS service record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxtFields {
    pub version: u16,
    pub id: Uuid,
    pub name: String,
    pub kind: DeviceKind,
    pub requires_pin: bool,
    pub account_fp: Option<String>,
}

/// Best-effort local device name without unsafe FFI calls.
pub fn default_device_name() -> String {
    #[cfg(target_os = "linux")]
    if let Ok(raw) = std::fs::read_to_string("/etc/hostname") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return truncate_name(trimmed);
        }
    }
    for key in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(raw) = std::env::var(key) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return truncate_name(trimmed);
            }
        }
    }
    match DeviceKind::current() {
        DeviceKind::Mobile => "Psytify Mobile".to_owned(),
        DeviceKind::Desktop => "Psytify Desktop".to_owned(),
    }
}

fn truncate_name(name: &str) -> String {
    let cleaned: String = name.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    let capped: String = trimmed.chars().take(48).collect();
    if capped.is_empty() { "Psytify".to_owned() } else { capped }
}

/// Builds the DNS-SD TXT property pairs for this device.
pub fn build_txt(
    id: Uuid,
    name: &str,
    kind: DeviceKind,
    account_fp: Option<&str>,
) -> Vec<(&'static str, String)> {
    let auth = if account_fp.is_some() { "account" } else { "pin" };
    let fp = account_fp.unwrap_or_default().to_owned();
    vec![
        ("v", PROTOCOL_VERSION.to_string()),
        ("id", id.to_string()),
        ("name", truncate_name(name)),
        ("kind", kind.as_str().to_owned()),
        ("auth", auth.to_owned()),
        ("fp", fp),
    ]
}

/// Parses DNS-SD TXT properties from a key lookup closure.
pub fn parse_txt<'a>(get: impl Fn(&str) -> Option<&'a str>) -> Option<TxtFields> {
    let version = get("v")?.parse::<u16>().ok()?;
    if version != PROTOCOL_VERSION {
        return None;
    }
    let id = Uuid::parse_str(get("id")?).ok()?;
    let name = truncate_name(get("name").unwrap_or("Psytify"));
    let kind = DeviceKind::parse(get("kind").unwrap_or("desktop"));
    let fp = get("fp").map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    let requires_pin = match get("auth") {
        Some("account") => fp.is_none(),
        _ => true,
    };
    Some(TxtFields { version, id, name, kind, requires_pin, account_fp: fp })
}

/// Picks the best reachable LAN socket address from a resolved mDNS service.
pub fn pick_socket_addr(
    v4: impl IntoIterator<Item = Ipv4Addr>,
    all: impl IntoIterator<Item = IpAddr>,
    port: u16,
) -> Option<SocketAddr> {
    if port == 0 {
        return None;
    }
    let v4_list: Vec<Ipv4Addr> = v4.into_iter().collect();
    if let Some(ip) = v4_list.iter().copied().find(|ip| !ip.is_loopback() && !ip.is_link_local()) {
        return Some(SocketAddr::new(IpAddr::V4(ip), port));
    }
    if let Some(ip) = v4_list.into_iter().next() {
        return Some(SocketAddr::new(IpAddr::V4(ip), port));
    }
    let all_list: Vec<IpAddr> = all.into_iter().collect();
    if let Some(ip) = all_list.iter().copied().find(|ip| !ip.is_loopback()) {
        return Some(SocketAddr::new(ip, port));
    }
    all_list.into_iter().next().map(|ip| SocketAddr::new(ip, port))
}

/// Wrapper around `mdns_sd::ServiceDaemon` for registering this device and browsing peers.
pub struct MdnsHandle {
    daemon: ServiceDaemon,
    self_id: Uuid,
    fullname: Option<String>,
}

impl MdnsHandle {
    pub fn start(self_id: Uuid) -> Result<(Self, Receiver<ServiceEvent>), mdns_sd::Error> {
        let daemon = ServiceDaemon::new()?;
        let events = daemon.browse(SERVICE_TYPE)?;
        Ok((Self { daemon, self_id, fullname: None }, events))
    }

    /// Registers or updates this device's mDNS advertisement.
    pub fn advertise(
        &mut self,
        name: &str,
        kind: DeviceKind,
        port: u16,
        account_fp: Option<&str>,
    ) -> Result<(), mdns_sd::Error> {
        if port == 0 {
            return Ok(());
        }
        let short = &self.self_id.simple().to_string()[..8];
        let instance = format!("psytify-{short}");
        let host = format!("psytify-{short}.local.");
        let props = build_txt(self_id_val(self.self_id), name, kind, account_fp);
        let info = ServiceInfo::new(SERVICE_TYPE, &instance, &host, (), port, &props[..])?.enable_addr_auto();
        let fullname = info.get_fullname().to_owned();
        self.daemon.register(info)?;
        self.fullname = Some(fullname);
        Ok(())
    }

    pub fn rebrowse(&self) -> Result<Receiver<ServiceEvent>, mdns_sd::Error> {
        let _ = self.daemon.stop_browse(SERVICE_TYPE);
        self.daemon.browse(SERVICE_TYPE)
    }

    pub fn shutdown(self) {
        if let Some(fullname) = self.fullname {
            let _ = self.daemon.unregister(&fullname);
        }
        let _ = self.daemon.stop_browse(SERVICE_TYPE);
        let _ = self.daemon.shutdown();
    }
}

fn self_id_val(id: Uuid) -> Uuid {
    id
}

/// Converts a resolved `mdns-sd` service into a [`DiscoveredPeer`], filtering out `self_id`.
pub fn peer_from_resolved(resolved: &mdns_sd::ResolvedService, self_id: Uuid) -> Option<DiscoveredPeer> {
    if !resolved.is_valid() {
        return None;
    }
    let props = resolved.get_properties();
    let txt = parse_txt(|k| props.get_property_val_str(k))?;
    if txt.id == self_id {
        return None;
    }
    let port = resolved.get_port();
    let v4 = resolved.get_addresses_v4();
    let all: Vec<IpAddr> = resolved.get_addresses().iter().map(|s| s.to_ip_addr()).collect();
    let addr = pick_socket_addr(v4, all, port)?;
    Some(DiscoveredPeer {
        id: txt.id,
        fullname: resolved.get_fullname().to_owned(),
        name: txt.name,
        kind: txt.kind,
        addr,
        account_fp: txt.account_fp,
        requires_pin: txt.requires_pin,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::net::Ipv6Addr;

    #[test]
    fn txt_roundtrip_signed_in_and_signed_out() {
        let id = Uuid::new_v4();
        let signed_in = build_txt(id, "Living Room PC", DeviceKind::Desktop, Some("deadbeefcafebabe"));
        let map: HashMap<&str, String> = signed_in.into_iter().collect();
        let parsed = parse_txt(|k| map.get(k).map(String::as_str)).unwrap();
        assert_eq!(parsed.id, id);
        assert_eq!(parsed.name, "Living Room PC");
        assert_eq!(parsed.kind, DeviceKind::Desktop);
        assert!(!parsed.requires_pin);
        assert_eq!(parsed.account_fp.as_deref(), Some("deadbeefcafebabe"));

        let signed_out = build_txt(id, "Pixel 9", DeviceKind::Mobile, None);
        let map_out: HashMap<&str, String> = signed_out.into_iter().collect();
        let parsed_out = parse_txt(|k| map_out.get(k).map(String::as_str)).unwrap();
        assert_eq!(parsed_out.kind, DeviceKind::Mobile);
        assert!(parsed_out.requires_pin);
        assert_eq!(parsed_out.account_fp, None);
    }

    #[test]
    fn txt_rejects_unknown_version_or_missing_id() {
        let bad_ver = HashMap::from([("v", "99"), ("id", "00000000-0000-0000-0000-000000000001")]);
        assert!(parse_txt(|k| bad_ver.get(k).copied()).is_none());

        let no_id = HashMap::from([("v", "1")]);
        assert!(parse_txt(|k| no_id.get(k).copied()).is_none());
    }

    #[test]
    fn pick_socket_addr_prefers_lan_ipv4() {
        let lan = Ipv4Addr::new(192, 168, 1, 42);
        let lo = Ipv4Addr::LOCALHOST;
        let v6 = IpAddr::V6(Ipv6Addr::LOCALHOST);
        let chosen = pick_socket_addr([lo, lan], [IpAddr::V4(lo), IpAddr::V4(lan), v6], 45678);
        assert_eq!(chosen, Some(SocketAddr::new(IpAddr::V4(lan), 45678)));
        assert_eq!(pick_socket_addr([], [], 45678), None);
        assert_eq!(pick_socket_addr([lan], [IpAddr::V4(lan)], 0), None);
    }
}
