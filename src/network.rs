use crate::modem::get_status;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, net::Ipv4Addr, process::Command};

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Device {
    pub ip: String,
    pub mac: String,
    pub name: String,
    pub origin: &'static str,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Wifi {
    pub ssid: String,
    pub ap: String,
    pub strength: Option<i32>,
    pub unit: String,
    pub channel: String,
    pub noise: Option<i32>,
    pub rate: String,
    pub phy: String,
}
pub type Counters = BTreeMap<String, [u64; 2]>;

impl Device {
    pub fn key(&self) -> &str {
        if self.mac.is_empty() {
            &self.ip
        } else {
            &self.mac
        }
    }
}
fn cmd(name: &str, args: &[&str]) -> Option<String> {
    let mut c = Command::new(name);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x08000000);
    }
    let o = c.env("LC_ALL", "C").args(args).output().ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}
fn mac(s: &str) -> Option<String> {
    let v = s
        .split([':', '-'])
        .map(|x| {
            if x.len() <= 2 {
                u8::from_str_radix(x, 16).ok()
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>()?;
    if v == [2, 0, 0, 0, 0, 0] || v.len() != 6 || v[0] & 1 != 0 || v.iter().all(|x| *x == 0) {
        return None;
    }
    Some(
        v.iter()
            .map(|x| format!("{x:02X}"))
            .collect::<Vec<_>>()
            .join(":"),
    )
}
fn device(ip: &str, id: &str, name: &str) -> Option<Device> {
    let ip = ip.trim_matches(['(', ')']).parse::<Ipv4Addr>().ok()?;
    if !ip.is_private() {
        return None;
    }
    Some(Device {
        ip: ip.to_string(),
        mac: mac(id)?,
        origin: "Router",
        name: name.chars().filter(|c| !c.is_control()).take(64).collect(),
    })
}
fn neighbors(s: &str) -> Vec<Device> {
    s.lines()
        .filter_map(|l| {
            let words: Vec<_> = l.split_whitespace().collect();
            if words.iter().any(|v| {
                matches!(
                    *v,
                    "FAILED" | "INCOMPLETE" | "PERMANENT" | "static" | "permanent"
                )
            }) {
                return None;
            }
            let ip = words
                .iter()
                .find(|w| w.trim_matches(['(', ')']).parse::<Ipv4Addr>().is_ok())?;
            if words
                .iter()
                .any(|w| matches!(*w, "02:00:00:00:00:00" | "2:0:0:0:0:0"))
            {
                let ip = crate::oip(ip.trim_matches(['(', ')']))?;
                return Some(Device {
                    ip: ip.to_string(),
                    mac: String::new(),
                    origin: "Neighbor",
                    name: String::new(),
                });
            }
            let id = words.iter().find(|w| mac(w).is_some())?;
            device(ip, id, "")
        })
        .collect()
}

fn zte(s: &str) -> Option<Vec<Device>> {
    let v: serde_json::Value = serde_json::from_str(s).ok()?;
    let field = v
        .get("station_list")
        .or_else(|| v.get("stations"))
        .unwrap_or(&v);
    let decoded: serde_json::Value;
    let list = if let Some(text) = field.as_str() {
        decoded = serde_json::from_str(text).ok()?;
        decoded.as_array()?
    } else {
        field.as_array()?
    };
    let devices: Vec<_> = list
        .iter()
        .filter_map(|item| {
            let get = |keys: &[&str]| {
                keys.iter()
                    .find_map(|k| item.get(*k)?.as_str())
                    .unwrap_or("")
            };
            device(
                get(&[
                    "ip_addr",
                    "ip",
                    "ip_address",
                    "ipAddr",
                    "ipAddress",
                    "IPAddress",
                ]),
                get(&[
                    "mac_addr",
                    "mac",
                    "mac_address",
                    "macAddr",
                    "macAddress",
                    "MACAddress",
                ]),
                get(&["hostname", "host_name", "hostName", "device_name", "name"]),
            )
        })
        .collect();
    (list.is_empty() || !devices.is_empty()).then_some(devices)
}
fn huawei(s: &str) -> Option<Vec<Device>> {
    #[derive(Deserialize)]
    struct Response {
        #[serde(rename = "Hosts")]
        hosts: Hosts,
    }
    #[derive(Deserialize)]
    struct Hosts {
        #[serde(rename = "Host", default)]
        items: Vec<Host>,
    }
    #[derive(Deserialize)]
    struct Host {
        #[serde(rename = "IpAddress")]
        ip: String,
        #[serde(rename = "MacAddress")]
        id: String,
        #[serde(rename = "HostName", default)]
        name: String,
        #[serde(rename = "Active", default)]
        active: String,
    }
    let r: Response = quick_xml::de::from_str(s).ok()?;
    Some(
        r.hosts
            .items
            .iter()
            .filter(|h| h.active != "0")
            .filter_map(|h| device(&h.ip, &h.id, &h.name))
            .collect(),
    )
}
#[derive(Default, Serialize)]
pub struct Discovery {
    pub status: String,
    pub reported: Option<usize>,
    pub local: usize,
    pub cache: bool,
}
fn ipv6_neighbors(s: &str) -> Vec<Device> {
    s.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let ip = words
                .next()?
                .split('%')
                .next()?
                .parse::<std::net::Ipv6Addr>()
                .ok()?;
            if ip.is_multicast()
                || ip.is_loopback()
                || ip.is_unspecified()
                || line.contains("FAILED")
                || line.contains("INCOMPLETE")
            {
                return None;
            }
            let id = words.find_map(mac)?;
            Some(Device {
                ip: ip.to_string(),
                mac: id,
                name: String::new(),
                origin: "Neighbor",
            })
        })
        .collect()
}
fn read_router(kind: &str, ip: Ipv4Addr) -> Result<Vec<Device>, String> {
    let z = kind == "--zte";
    let path = if z {
        "/goform/goform_get_cmd_process?isTest=false&cmd=station_list&multi_data=1"
    } else {
        "/api/wlan/host-list"
    };
    let body = get_status(ip, path).map_err(|e| format!("Router HTTP · {e}"))?;
    let clients = if z { zte(&body) } else { huawei(&body) };
    clients.ok_or_else(|| {
        let prefix = body
            .trim_start()
            .chars()
            .take(128)
            .collect::<String>()
            .to_ascii_lowercase();
        if prefix.contains("<html") || prefix.contains("<!doctype") {
            "Router returned a web page. Check for a login in the admin panel."
        } else if body.is_empty() {
            "Router returned an empty response."
        } else {
            "No readable client list. This firmware may require a login or a different API."
        }
        .into()
    })
}
fn merge(
    mut reported: Option<Vec<Device>>,
    local: Vec<Device>,
    gw: Option<Ipv4Addr>,
    own: Option<Ipv4Addr>,
) -> (Vec<Device>, Option<usize>) {
    let excluded = |d: &Device| {
        d.ip.parse::<Ipv4Addr>()
            .is_ok_and(|ip| Some(ip) == gw || Some(ip) == own)
    };
    let mut by_mac = BTreeMap::new();
    if let Some(devices) = &mut reported {
        for d in devices.drain(..).filter(|d| !excluded(d)) {
            by_mac.insert(d.mac.clone(), d);
        }
    }
    let count = reported.map(|_| by_mac.len());
    let skip: Vec<_> = local
        .iter()
        .filter(|d| excluded(d))
        .map(|d| d.mac.clone())
        .collect();
    for mut d in local {
        if excluded(&d)
            || (!d.mac.is_empty() && skip.contains(&d.mac))
            || (d.mac.is_empty() && by_mac.values().any(|known| known.ip == d.ip))
        {
            continue;
        }
        d.origin = "Neighbor";
        by_mac.entry(d.key().to_string()).or_insert(d);
    }
    let mut devices: Vec<_> = by_mac.into_values().collect();
    devices.sort_by_key(|d| d.origin == "Neighbor");
    (devices, count)
}
pub fn clients(
    router: Option<(&str, Ipv4Addr)>,
    gw: Option<Ipv4Addr>,
    own: Option<Ipv4Addr>,
) -> (Discovery, Vec<Device>) {
    let mut info = Discovery::default();
    let reported = match router {
        Some((kind, ip)) => match read_router(kind, ip) {
            Ok(v) => {
                info.status = "Router client list received.".into();
                Some(v)
            }
            Err(e) => {
                info.status = e;
                None
            }
        },
        None => {
            info.status = "Only local observations are shown.".into();
            None
        }
    };
    let (v4, v6) = if cfg!(target_os = "linux") {
        (
            cmd("ip", &["-4", "neigh", "show"]),
            cmd("ip", &["-6", "neigh", "show"]),
        )
    } else if cfg!(windows) {
        (
            cmd("arp.exe", &["-a"]),
            cmd("netsh.exe", &["interface", "ipv6", "show", "neighbors"]),
        )
    } else {
        (
            cmd("/usr/sbin/arp", &["-an"]),
            cmd("/usr/sbin/ndp", &["-an"]),
        )
    };
    info.cache = v4.is_some() || v6.is_some();
    let mut local = neighbors(&v4.unwrap_or_default());
    local.extend(ipv6_neighbors(&v6.unwrap_or_default()));
    let (list, count) = merge(reported, local, gw, own);
    info.reported = count;
    info.local = list.len() - count.unwrap_or(0);
    (info, list)
}
pub fn local_ip(gw: Ipv4Addr) -> Option<Ipv4Addr> {
    let s = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    s.connect((gw, 80)).ok()?;
    match s.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) => Some(ip),
        _ => None,
    }
}
#[test]
fn merge_clients() {
    let r = zte(
        r#"{"station_list":"[{\"ipAddr\":\"192.168.1.3\",\"macAddr\":\"02:01:02:03:04:05\"}]"}"#,
    );
    let mut local = neighbors(
        "? (192.168.1.1) at a:b:c:d:e:f on en0 ifscope [ethernet]\n? (192.168.1.3) at 2:1:2:3:4:5 on en0",
    );
    local.extend(ipv6_neighbors(
        "fe80::32%en0 2:1:2:3:4:5 en0 7s S\nfe80::34%en0 2:1:2:3:4:6 en0 7s S",
    ));
    let (v, n) = merge(r, local, Some(Ipv4Addr::new(192, 168, 1, 1)), None);
    assert_eq!(n, Some(1));
    assert_eq!(v.len(), 2);
    assert_eq!(v[0].origin, "Router");
    assert_eq!(v[1].ip, "fe80::34");
    assert_eq!(merge(None, vec![], None, None).1, None);
}
fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case(key).then_some(v.trim())
    })
}
pub fn wifi() -> Wifi {
    let mut w = Wifi::default();
    if cfg!(windows) {
        let s = cmd("netsh.exe", &["wlan", "show", "interfaces"]).unwrap_or_default();
        w.ssid = field(&s, "SSID").unwrap_or("").into();
        w.ap = field(&s, "BSSID")
            .or_else(|| field(&s, "AP BSSID"))
            .and_then(mac)
            .unwrap_or_default();
        w.strength = field(&s, "Signal").and_then(|n| n.trim_end_matches('%').parse().ok());
        w.channel = field(&s, "Channel").unwrap_or("").into();
        w.rate = field(&s, "Transmit rate (Mbps)").unwrap_or("").into();
        w.phy = field(&s, "Radio type").unwrap_or("").into();
        w.unit = "%".into()
    } else if cfg!(target_os = "macos") {
        let s =
            cmd("/usr/sbin/system_profiler", &["SPAirPortDataType", "-json"]).unwrap_or_default();
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) {
            if let Some(link) = v["SPAirPortDataType"][0]["spairport_airport_interfaces"]
                .as_array()
                .and_then(|a| {
                    a.iter()
                        .find_map(|x| x.get("spairport_current_network_information"))
                })
            {
                w.ssid = link["_name"].as_str().unwrap_or("").into();
                w.ap = link["spairport_network_bssid"]
                    .as_str()
                    .and_then(mac)
                    .unwrap_or_default();
                w.strength = link["spairport_signal_noise"]
                    .as_str()
                    .or_else(|| link["spairport_network_signal_noise"].as_str())
                    .and_then(|n| n.split_whitespace().next()?.parse().ok());
                let val = |key: &str| {
                    link[key]
                        .as_str()
                        .map(str::to_owned)
                        .or_else(|| link[key].as_u64().map(|x| x.to_string()))
                        .unwrap_or_default()
                };
                w.channel = val("spairport_network_channel");
                w.rate = val("spairport_network_rate");
                w.phy = val("spairport_network_phymode");
                w.noise = link["spairport_signal_noise"]
                    .as_str()
                    .or_else(|| link["spairport_network_signal_noise"].as_str())
                    .and_then(|s| s.split_once('/')?.1.split_whitespace().next()?.parse().ok());
                w.unit = "dBm".into();
            }
        }
    } else {
        let s = cmd(
            "nmcli",
            &[
                "-t",
                "--escape",
                "no",
                "-f",
                "IN-USE,SIGNAL,BSSID,SSID",
                "dev",
                "wifi",
                "list",
                "--rescan",
                "no",
            ],
        )
        .unwrap_or_default();
        if let Some((signal, rest)) = s
            .lines()
            .find_map(|l| l.strip_prefix("*:")?.split_once(':'))
        {
            if let (Some(b), Some(name)) = (rest.get(..17), rest.get(18..)) {
                w.ap = mac(b).unwrap_or_default();
                w.ssid = name.into();
                w.strength = signal.parse().ok();
                w.unit = "%".into()
            }
        }
    }
    if w.ssid.starts_with('<') {
        w.ssid.clear()
    }
    w
}
pub fn counters() -> Counters {
    let mut result = Counters::new();
    let mut add = |name: &str, a: &str, b: &str| {
        if let (Ok(a), Ok(b)) = (a.parse(), b.parse()) {
            result.insert(name.into(), [a, b]);
        }
    };
    if cfg!(windows) {
        let s=cmd("powershell.exe",&["-NoProfile","-NonInteractive","-Command","Get-NetAdapter -Physical | Get-NetAdapterStatistics | ForEach-Object { '{0}|{1}|{2}' -f $_.Name,$_.ReceivedBytes,$_.SentBytes }"]).unwrap_or_default();
        for line in s.lines() {
            if let [id, a, b] = line.split('|').collect::<Vec<_>>()[..] {
                add(id, a, b)
            }
        }
    } else if cfg!(target_os = "macos") {
        let s = cmd("/usr/sbin/netstat", &["-ibn"]).unwrap_or_default();
        for l in s.lines() {
            let v: Vec<_> = l.split_whitespace().collect();
            if v.len() >= 10 && v[0].starts_with("en") && v[2].starts_with("<Link") {
                add(v[0], v[6], v[9])
            }
        }
    } else {
        for l in std::fs::read_to_string("/proc/net/dev")
            .unwrap_or_default()
            .lines()
        {
            if let Some((k, row)) = l.split_once(':') {
                let k = k.trim();
                let v: Vec<_> = row.split_whitespace().collect();
                if v.len() >= 9
                    && !["lo", "docker", "br-", "veth", "tun", "wg", "virbr"]
                        .iter()
                        .any(|p| k.starts_with(p))
                {
                    add(k, v[0], v[8])
                }
            }
        }
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn masked_neighbors() {
        let n = neighbors(
            "? (192.168.1.1) at 2:0:0:0:0:0 on en0\n? (192.168.1.7) at 02:00:00:00:00:00 on en0\n? (192.168.1.8) at 02:00:00:00:00:00 on en0",
        );
        let (rows, _) = merge(None, n, Some(Ipv4Addr::new(192, 168, 1, 1)), None);
        assert_eq!(rows.len(), 2);
        assert_ne!(rows[0].key(), rows[1].key());
        assert!(rows[0].mac.is_empty());
    }
    #[test]
    fn platforms() {
        assert!(mac("02:00:00:00:00:00").is_none());
        assert!(mac("02:00:00:00:00:01").is_some());
        for s in [
            "? (192.168.1.2) at 2:a:b:c:d:e on en0",
            "192.168.1.2 02-0a-0b-0c-0d-0e dynamic",
            "192.168.1.2 dev wlan0 lladdr 02:0a:0b:0c:0d:0e STALE",
        ] {
            assert_eq!(neighbors(s)[0].mac, "02:0A:0B:0C:0D:0E")
        }
        assert!(neighbors("192.168.1.255 ff-ff-ff-ff-ff-ff static").is_empty());
    }
    #[test]
    fn clients() {
        assert!(zte("{}").is_none());
        assert_eq!(
            zte(r#"{"station_list":[{"ip_addr":"10.0.0.9","mac_addr":"02:00:00:00:00:09"}]}"#)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(huawei("<response><Hosts><Host><IpAddress>10.0.0.9</IpAddress><MacAddress>02:00:00:00:00:09</MacAddress></Host></Hosts></response>").unwrap().len(),1);
    }
}
