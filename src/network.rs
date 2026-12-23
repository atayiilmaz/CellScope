use crate::modem::get_status;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, net::Ipv4Addr, process::Command};

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Device {
    pub ip: String,
    pub mac: String,
    pub name: String,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Wifi {
    pub ssid: String,
    pub ap: String,
    pub strength: Option<i32>,
    pub unit: String,
}
pub type Counters = BTreeMap<String, [u64; 2]>;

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
    if v.len() != 6 || v[0] & 1 != 0 || v.iter().all(|x| *x == 0) {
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
            let id = words.iter().find(|w| mac(w).is_some())?;
            device(ip, id, "")
        })
        .collect()
}

fn zte(s: &str) -> Option<Vec<Device>> {
    let v: serde_json::Value = serde_json::from_str(s).ok()?;
    let list = v
        .get("station_list")
        .or_else(|| v.get("stations"))?
        .as_array()?;
    let devices: Vec<_> = list
        .iter()
        .filter_map(|item| {
            let get = |keys: &[&str]| {
                keys.iter()
                    .find_map(|k| item.get(*k)?.as_str())
                    .unwrap_or("")
            };
            device(
                get(&["ip_addr", "ip", "ip_address"]),
                get(&["mac_addr", "mac", "mac_address"]),
                get(&["hostname", "host_name", "name"]),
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
pub fn clients(router: Option<(&str, Ipv4Addr)>) -> (&'static str, Vec<Device>) {
    let (source, mut list) = match router {
        Some(("--zte", ip)) => (
            "ZTE station list",
            get_status(
                ip,
                "/goform/goform_get_cmd_process?isTest=false&cmd=station_list&multi_data=1",
            )
            .and_then(|s| zte(&s)),
        ),
        Some((_, ip)) => (
            "Huawei WLAN clients",
            get_status(ip, "/api/wlan/host-list").and_then(|s| huawei(&s)),
        ),
        None => ("", None),
    };
    let mut title = source;
    if list.is_none() {
        title = if router.is_some() {
            "Router unavailable · neighbor cache"
        } else {
            "Local neighbor cache"
        };
        let output = if cfg!(target_os = "linux") {
            cmd("ip", &["-4", "neigh", "show"])
        } else if cfg!(windows) {
            cmd("arp.exe", &["-a"])
        } else {
            cmd("/usr/sbin/arp", &["-an"])
        };
        if output.is_none() {
            return ("Device data unavailable", vec![]);
        }
        list = output.map(|s| neighbors(&s));
    }
    let mut v = list.unwrap_or_default();
    v.sort_by(|a, b| a.mac.cmp(&b.mac));
    v.dedup_by(|a, b| a.mac == b.mac);
    (title, v)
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
    fn platforms() {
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
