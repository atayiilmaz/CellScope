// Local service browsing. Never follow URLs advertised by a peer.
use crate::network::Device;
use std::{
    collections::BTreeMap,
    net::{Ipv4Addr, SocketAddr, UdpSocket},
    time::{Duration, Instant},
};

const SERVICES: [(&str, &str); 8] = [
    ("_airplay._tcp.local", "AirPlay"),
    ("_googlecast._tcp.local", "Cast"),
    ("_ipp._tcp.local", "Printer"),
    ("_raop._tcp.local", "Audio"),
    ("_companion-link._tcp.local", "Companion"),
    ("_hap._tcp.local", "HomeKit"),
    ("_apple-mobdev2._tcp.local", "Mobile sync"),
    ("_device-info._tcp.local", "Device info"),
];

fn query(service: &str) -> Vec<u8> {
    let mut msg = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for part in service.split('.') {
        msg.push(part.len() as u8);
        msg.extend(part.as_bytes());
    }
    msg.extend([0, 0, 12, 0, 1]);
    msg
}
// Limit both compression jumps and decoded length on untrusted datagrams.
fn name(buf: &[u8], offset: &mut usize) -> Option<String> {
    let mut cursor = *offset;
    let mut jumped = false;
    let mut text = String::new();
    for _ in 0..64 {
        let n = *buf.get(cursor)? as usize;
        cursor += 1;
        if n == 0 {
            if !jumped {
                *offset = cursor;
            }
            return Some(text);
        }
        if n & 192 == 192 {
            let dest = ((n & 63) << 8) | *buf.get(cursor)? as usize;
            if dest >= cursor - 1 {
                return None;
            }
            if !jumped {
                *offset = cursor + 1;
                jumped = true;
            }
            cursor = dest;
        } else {
            if n > 63 || text.len() + n > 254 {
                return None;
            }
            if !text.is_empty() {
                text.push('.')
            }
            text.push_str(std::str::from_utf8(buf.get(cursor..cursor + n)?).ok()?);
            cursor += n;
        }
    }
    None
}
fn word(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]) as usize)
}
fn mdns(b: &[u8]) -> Option<(String, &'static str)> {
    if b.get(2)? & 128 == 0 {
        return None;
    }
    let mut pos = 12;
    for _ in 0..word(b, 4)?.min(16) {
        name(b, &mut pos)?;
        pos += 4;
    }
    for _ in 0..word(b, 6)?.min(64) {
        let owner = name(b, &mut pos)?;
        let kind = word(b, pos)?;
        let size = word(b, pos + 8)?;
        let end = pos + 10 + size;
        if end > b.len() {
            return None;
        }
        if kind == 12 && b[pos + 4..pos + 8] != [0; 4] {
            if let Some((_, service)) = SERVICES
                .iter()
                .find(|(s, _)| s.eq_ignore_ascii_case(&owner))
            {
                let mut cursor = pos + 10;
                let instance = name(&b[..end], &mut cursor)?;
                if cursor != end {
                    return None;
                }
                let label = instance.get(..instance.len().checked_sub(owner.len() + 1)?)?;
                return Some((
                    label.chars().filter(|c| !c.is_control()).take(64).collect(),
                    service,
                ));
            }
        }
        pos = end;
    }
    None
}

#[derive(Default)]
pub struct Browse {
    pub status: &'static str,
    pub last: u64,
    pub peers: BTreeMap<String, (String, &'static str, u64)>,
}
impl Browse {
    pub fn poll(&mut self, own: Ipv4Addr, gw: Option<Ipv4Addr>, now: u64) {
        self.last = now;
        self.peers.retain(|_, v| now.saturating_sub(v.2) < 90);
        self.status = "Local discovery unavailable";
        let Ok(sock) = UdpSocket::bind((own, 0)) else {
            return;
        };
        if sock.set_multicast_ttl_v4(1).is_err() {
            return;
        }
        let mut sent = 0;
        for (service, _) in SERVICES {
            if sock.send_to(&query(service), ("224.0.0.251", 5353)).is_ok() {
                sent += 1
            }
        }
        let request=b"M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: upnp:rootdevice\r\n\r\n";
        let upnp = sock.send_to(request, ("239.255.255.250", 1900)).is_ok();
        self.status = match (sent > 0, upnp) {
            (true, true) => "Bonjour + SSDP",
            (true, false) => "Bonjour only",
            (false, true) => "SSDP only",
            _ => return,
        };
        let deadline = Instant::now() + Duration::from_millis(1200);
        let mut buf = [0; 4096];
        for _ in 0..256 {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() || sock.set_read_timeout(Some(remaining)).is_err() {
                break;
            }
            let Ok((n, SocketAddr::V4(src))) = sock.recv_from(&mut buf) else {
                break;
            };
            let ip = *src.ip();
            if !ip.is_private() || ip == own || Some(ip) == gw {
                continue;
            }
            let key = ip.to_string();
            if self.peers.len() >= 256 && !self.peers.contains_key(&key) {
                continue;
            }
            if src.port() == 5353 {
                if let Some((label, service)) = mdns(&buf[..n]) {
                    self.peers.insert(key, (label, service, now));
                }
            } else if buf[..n].starts_with(b"HTTP/1.1 200 ")
                && String::from_utf8_lossy(&buf[..n])
                    .lines()
                    .any(|s| s.trim().eq_ignore_ascii_case("ST: upnp:rootdevice"))
            {
                self.peers
                    .entry(key)
                    .and_modify(|v| {
                        if v.1 == "UPnP" {
                            v.2 = now
                        }
                    })
                    .or_insert((String::new(), "UPnP", now));
            }
        }
    }
    pub fn combine(&self, list: &mut Vec<Device>) {
        for (ip, (label, service, _)) in &self.peers {
            let origin = if *service == "UPnP" { "SSDP" } else { "mDNS" };
            if let Some(d) = list.iter_mut().find(|d| d.ip == *ip) {
                if d.name.is_empty() {
                    d.name = label.clone()
                }
                if d.origin == "Neighbor" {
                    d.origin = origin
                }
            } else {
                list.push(Device {
                    ip: ip.clone(),
                    mac: String::new(),
                    origin,
                    name: label.clone(),
                })
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ptr_response() {
        let mut b = query(SERVICES[0].0);
        b[2] = 132;
        b[7] = 1;
        b.extend([192, 12, 0, 12, 0, 1, 0, 0, 0, 120, 0, 5, 2, 84, 86, 192, 12]);
        assert_eq!(mdns(&b), Some(("TV".into(), "AirPlay")));
        for n in 0..b.len() {
            assert_eq!(mdns(&b[..n]), None)
        }
        assert!(name(&[192, 0], &mut 0).is_none());
    }
    #[test]
    fn merge_responder() {
        let mut state = Browse::default();
        state
            .peers
            .insert("10.0.0.7".into(), ("TV".into(), "Cast", 1));
        let mut list = vec![Device {
            ip: "10.0.0.7".into(),
            mac: "02:11:22:33:44:55".into(),
            name: String::new(),
            origin: "Neighbor",
        }];
        state.combine(&mut list);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "TV");
        assert_eq!(list[0].origin, "mDNS")
    }
}
