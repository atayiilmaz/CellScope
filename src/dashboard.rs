use crate::{network::*, now, oip};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    fs,
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    process::Command,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
type History = BTreeMap<u64, [u64; 3]>;

fn delta(old: &Counters, new: &Counters) -> Option<[u64; 2]> {
    let mut sum = [0, 0];
    let mut ok = false;
    for (id, v) in new {
        if let Some(last) = old.get(id) {
            if v[0] >= last[0] && v[1] >= last[1] {
                for k in 0..2 {
                    sum[k] += v[k] - last[k]
                }
                ok = true
            }
        }
    }
    ok.then_some(sum)
}
#[derive(Default)]
struct Watch {
    seen: HashSet<String>,
    source: String,
    wifi: Wifi,
    weak: bool,
    seq: u64,
    log: VecDeque<Value>,
}
impl Watch {
    fn event(&mut self, text: String) {
        self.seq += 1;
        self.log.push_front(json!([self.seq, now(), text]));
        self.log.truncate(40);
    }
    fn update(&mut self, source: &str, list: &[Device], w: Wifi) {
        let switched = !self.wifi.ssid.is_empty() && !w.ssid.is_empty() && self.wifi.ssid != w.ssid;
        if switched {
            self.event(format!("Wi-Fi changed to {}", w.ssid));
            self.weak = false
        } else if !self.wifi.ap.is_empty() && !w.ap.is_empty() && self.wifi.ap != w.ap {
            self.event("Wi-Fi access point changed".into())
        }
        if let Some(s) = w.strength {
            let threshold = if w.unit == "dBm" { -75 } else { 35 };
            if s <= threshold && !self.weak {
                self.weak = true;
                self.event(format!("Weak Wi-Fi signal · {s} {}", w.unit))
            }
            if s >= threshold + 8 && self.weak {
                self.weak = false;
                self.event("Wi-Fi signal recovered".into())
            }
        }
        if !w.ssid.is_empty() || !w.ap.is_empty() {
            self.wifi = w
        }
        let baseline = self.source != source || switched;
        if baseline {
            self.seen.clear();
            self.source = source.into()
        }
        for d in list {
            if self.seen.insert(d.key().to_string()) && !baseline {
                let title = if d.origin != "Router" {
                    "New device observed"
                } else {
                    "New router client"
                };
                self.event(format!(
                    "{title} · {}",
                    if d.name.is_empty() { &d.ip } else { &d.name }
                ));
            }
        }
    }
}
fn mock(i: u64) -> (Vec<Device>, Wifi) {
    let names = [
        "Workspace laptop",
        "Living room TV",
        "Phone",
        "Game console",
        "Kitchen speaker",
        "Guest tablet",
    ];
    let devices = names
        .iter()
        .take(if i < 2 { 5 } else { 6 })
        .enumerate()
        .map(|(j, name)| Device {
            name: name.to_string(),
            origin: "Demo",
            mac: format!("02:00:00:00:01:0{j}"),
            ip: format!("192.168.1.{}", 13 + j),
        })
        .collect();
    (
        devices,
        Wifi {
            ssid: "Studio Wi-Fi".into(),
            ap: if i < 3 { "AP 1" } else { "AP 2" }.into(),
            strength: Some(if (4..7).contains(&i) { -79 } else { -52 }),
            unit: "dBm".into(),
            channel: "44 (5 GHz)".into(),
            noise: Some(-93),
            rate: "866".into(),
            phy: "802.11ac".into(),
        },
    )
}
fn collect(
    shared: Arc<Mutex<String>>,
    demo: bool,
    browse: bool,
    router: Option<(String, Option<Ipv4Addr>)>,
) {
    let path = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(std::path::PathBuf::from)
        .unwrap_or_default()
        .join(".cellscope");
    let file = path.join("usage.json");
    let mut history: History = if demo {
        (0..24 * 35)
            .map(|i| {
                let h = now() / 3600 - i;
                (
                    h * 3600,
                    [
                        ((h * 1777) % 1400 + 12) * 1000000,
                        ((h * 37) % 200 + 5) * 1000000,
                        3 + h % 4,
                    ],
                )
            })
            .collect()
    } else {
        fs::read(&file)
            .ok()
            .and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default()
    };
    let mut watch = Watch::default();
    let mut prev = Counters::new();
    let mut stamp = now();
    let mut devices = vec![];
    let mut wifi = Wifi::default();
    let mut source = "";
    let mut saved = true;
    let mut live = VecDeque::new();
    let mut discovery = Discovery::default();
    let mut gw = None;
    let mut own = None;
    let mut radio: Option<Vec<String>> = None;
    let mut latency = VecDeque::new();
    let mut session = [0u64; 2];
    let mut first = BTreeMap::new();
    let mut target = None;
    let mut services = crate::discovery::Browse::default();
    let mut generation = 0u64;
    let started = now();
    for i in 0u64.. {
        let start = std::time::Instant::now();
        if demo {
            source = "Simulated clients";
            (devices, wifi) = mock(i);
            gw = Some(Ipv4Addr::new(192, 168, 1, 1));
            own = Some(Ipv4Addr::new(192, 168, 1, 12));
            discovery.local = devices.len();
            discovery.cache = true;
            services.status = "Simulated discovery";
            services.last = now();
            for (d, label) in
                devices
                    .iter_mut()
                    .zip(["Companion", "UPnP", "AirPlay", "UPnP", "Audio", "Cast"])
            {
                d.origin = if label == "UPnP" { "SSDP" } else { "mDNS" };
                services
                    .peers
                    .insert(d.ip.clone(), (d.name.clone(), label, now()));
            }
            latency.push_back(Some([3, 4, 9, 5, 4, 2, 6][i as usize % 7]));
        } else {
            if i % 4 == 0 {
                let next = crate::gateway();
                let addr = next.and_then(local_ip);
                let new_wifi = crate::network::wifi();
                if next != gw
                    || addr != own
                    || (!new_wifi.ssid.is_empty()
                        && !wifi.ssid.is_empty()
                        && new_wifi.ssid != wifi.ssid)
                {
                    services = crate::discovery::Browse::default();
                    generation += 1;
                    latency.clear();
                    first.clear();
                    watch.seen.clear();
                    watch.source.clear();
                    gw = next;
                    own = addr;
                }
                wifi = new_wifi;
            }
            target = router
                .as_ref()
                .and_then(|(kind, ip)| Some((kind.as_str(), (*ip).or(gw)?)));
            if i % 4 == 0 {
                radio = target.and_then(|(kind, ip)| {
                    if kind == "--zte" {
                        crate::Driver::Zte
                    } else {
                        crate::Driver::Huawei
                    }
                    .read(ip)
                });
            }
            if let Some(ip) = gw {
                latency.push_back(crate::ping(ip));
            }
            if i % 2 == 0 {
                if !browse {
                    services.status = "Service browsing off"
                } else if let Some(ip) = own.filter(|a| a.is_private()) {
                    if i % 6 == 0 || services.last == 0 {
                        services.poll(ip, gw, now());
                    }
                } else {
                    services.status = "Private IPv4 unavailable"
                }
                (discovery, devices) = clients(target, gw, own);
                services.combine(&mut devices);
                discovery.local = devices.len() - discovery.reported.unwrap_or(0);
                if router.is_some() && target.is_none() {
                    discovery.status =
                        "No private gateway detected. Specify a private router IPv4 address.".into()
                }
                source = if discovery.reported.is_some() {
                    "Router + local cache"
                } else if discovery.cache {
                    "Local neighbor cache"
                } else {
                    "Device data unavailable"
                };
            }
        }
        if latency.len() > 60 {
            latency.pop_front();
        }
        for d in &devices {
            first.entry(d.key().to_string()).or_insert_with(now);
        }
        if first.len() > 2048 {
            first.retain(|k, _| devices.iter().any(|d| d.key() == k));
        }
        watch.update(source, &devices, wifi.clone());
        let t = now();
        let dt = t.saturating_sub(stamp);
        let bytes = if demo {
            Some([
                3_000_000 + ((i + 3) * 31113337) % 90000000,
                2_000_000 + i * 317777 % 5000000,
            ])
        } else {
            let current = counters();
            let result = delta(&prev, &current).filter(|_| (1..=30).contains(&dt));
            prev = current;
            result
        };
        let speed = bytes.map(|v| v.map(|b| b as f64 * 8.0 / dt.max(1) as f64 / 1e6));
        stamp = t;
        if let Some([rx, tx]) = bytes {
            session[0] += rx;
            session[1] += tx;
            let h = history.entry(t / 900 * 900).or_default();
            h[0] += rx;
            h[1] += tx;
            h[2] = h[2].max(devices.len() as u64);
            history.retain(|&k, _| t.saturating_sub(k) < 400 * 86400);
            live.push_back(json!([
                t,
                speed,
                if devices.is_empty() && discovery.reported.is_none() {
                    None
                } else {
                    Some(devices.len())
                }
            ]));
            if live.len() > 60 {
                live.pop_front();
            }
            if !demo && (i == 1 || i % 6 == 0) {
                let tmp = path.join("usage.tmp");
                saved = fs::create_dir_all(&path)
                    .and_then(|_| fs::write(&tmp, serde_json::to_vec(&history)?))
                    .and_then(|_| fs::rename(tmp, &file))
                    .is_ok();
            }
        }
        let body = json!({"started":started,"generation":generation,"browse":services.status,"checked":services.last,"services":services.peers,"discovery":discovery,"gateway":gw,"own":own,"router":target.map(|(_,ip)|ip),"latency":latency,"first":first,"interfaces":prev.keys().collect::<Vec<_>>(),"session":session,"radio":radio.as_ref().map(|v|[&v[0],&v[3],&v[4],&v[5],&v[6],&v[7],&v[8],&v[9]]),"time":t,"demo":demo,"source":source,"devices":devices,"wifi":wifi,"alerts":watch.log,"speed":speed,"live":live,"saved":saved,"history":history.range(t.saturating_sub(35*86400)..).map(|(k,v)|(*k,v)).collect::<Vec<_>>(),"months":monthly(&history)});
        *shared.lock().unwrap() = body.to_string();
        thread::sleep(
            Duration::from_secs(if demo { 3 } else { 5 }).saturating_sub(start.elapsed()),
        );
    }
}
// Aggregate older 15-minute buckets by UTC day for compact transfers.
fn monthly(history: &History) -> History {
    let mut by_day = History::new();
    for (k, v) in history {
        let d = by_day.entry(k / 86400 * 86400).or_default();
        d[0] += v[0];
        d[1] += v[1];
        d[2] = d[2].max(v[2])
    }
    by_day
}
fn serve(mut s: TcpStream, shared: &Mutex<String>) -> io::Result<()> {
    s.set_read_timeout(Some(Duration::from_millis(900)))?;
    s.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut buf = [0; 8192];
    let mut len = 0;
    while len < buf.len() {
        let n = s.read(&mut buf[len..])?;
        if n == 0 {
            return Ok(());
        }
        len += n;
        if buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    let req = String::from_utf8_lossy(&buf[..len]);
    let has = |key: &str, value: &str| {
        req.lines().any(|l| {
            l.split_once(':')
                .is_some_and(|(k, v)| k.eq_ignore_ascii_case(key) && v.trim() == value)
        })
    };
    if !has("host", &s.local_addr()?.to_string()) {
        return Ok(());
    }
    let body;
    let (mime, data) = match req.lines().next().unwrap_or("") {
        "GET / HTTP/1.1" => ("text/html", include_str!("dashboard.html")),
        "GET /state HTTP/1.1" if has("x-cellscope", "1") => {
            body = shared.lock().unwrap().clone();
            ("application/json", body.as_str())
        }
        _ => return s.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n"),
    };
    write!(
        s,
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; connect-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'\r\nConnection: close\r\n\r\n{data}",
        data.len()
    )
}
pub fn run(args: &[String]) -> io::Result<()> {
    let browse = !matches!(args,[s] if s=="--no-browse");
    let (demo, router) = match args {
        [] => (false, None),
        [_] if !browse => (false, None),
        [d] if d == "--demo" => (true, None),
        [d, ip] if d == "--zte" || d == "--huawei" => (
            false,
            Some((
                d.clone(),
                if ip == "auto" {
                    None
                } else {
                    Some(oip(ip).ok_or_else(|| {
                        io::Error::other("Expected auto or a private router IPv4 address")
                    })?)
                },
            )),
        ),
        _ => {
            return Err(io::Error::other(
                "Use --dashboard [--demo | --no-browse | --zte IP | --huawei IP]",
            ));
        }
    };
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let url = format!("http://{}/", listener.local_addr()?);
    println!("Dashboard {url}  |  Stop with Ctrl+C");
    let state = Arc::new(Mutex::new("null".to_owned()));
    let shared = state.clone();
    thread::spawn(move || collect(shared, demo, browse, router));
    if std::env::var_os("CELLSCOPE_NO_OPEN").is_none() {
        let _ = if cfg!(windows) {
            Command::new("rundll32.exe")
                .args(["url.dll,FileProtocolHandler", &url])
                .spawn()
        } else {
            Command::new(if cfg!(target_os = "macos") {
                "open"
            } else {
                "xdg-open"
            })
            .arg(&url)
            .spawn()
        };
    }
    for s in listener.incoming().flatten() {
        let _ = serve(s, &state);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resets() {
        let a = Counters::from([("a".into(), [3, 5])]);
        let b = Counters::from([("a".into(), [8, 11])]);
        assert_eq!(delta(&a, &b), Some([5, 6]));
        assert_eq!(delta(&b, &a), None)
    }
    #[test]
    fn events() {
        let mut w = Watch::default();
        for i in 0..8 {
            let (d, s) = mock(i);
            w.update("demo", &d, s)
        }
        assert_eq!(w.log.len(), 4)
    }
    #[test]
    fn totals() {
        let h = History::from([(0, [12, 4, 1]), (900, [3, 1, 2])]);
        assert_eq!(monthly(&h)[&0], [15, 5, 2])
    }
}
