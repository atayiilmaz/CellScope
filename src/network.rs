use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::process::Command;
#[derive(Clone, Debug, Default)]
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
pub fn local_ip(gw: Ipv4Addr) -> Option<Ipv4Addr> {
    let s = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    s.connect((gw, 80)).ok()?;
    match s.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) => Some(ip),
        _ => None,
    }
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
