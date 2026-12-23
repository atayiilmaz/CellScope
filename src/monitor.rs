use crate::{Ping, network::*, now, ping, ui::History};
use eframe::egui::Context;
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    net::Ipv4Addr,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
pub type Usage = BTreeMap<u64, [u64; 3]>;
#[derive(Default, Clone)]
pub struct Sample {
    pub time: u64,
    pub gw: Option<Ipv4Addr>,
    pub local: Option<Ipv4Addr>,
    pub names: String,
    pub wifi: Wifi,
    pub speed: Option<[f64; 2]>,
    pub rtt: Ping,
    pub saved: bool,
}
#[derive(Default)]
pub struct State {
    pub samples: VecDeque<Sample>,
    pub total: [u64; 2],
    pub usage: Usage,
    pub events: VecDeque<(u64, String)>,
    pub test: History,
    pub testing: bool,
    pub message: String,
}
impl State {
    pub fn event(&mut self, t: u64, msg: String) {
        self.events.push_front((t, msg));
        self.events.truncate(100)
    }
    pub fn push(&mut self, s: Sample) {
        let t = s.time;
        if let Some(last) = self.samples.back() {
            let mut alerts = vec![];
            if s.gw != last.gw {
                alerts.push("Default gateway changed".to_owned())
            }
            if !s.wifi.ssid.is_empty()
                && !last.wifi.ssid.is_empty()
                && s.wifi.ssid != last.wifi.ssid
            {
                alerts.push("Wi-Fi network changed".into())
            } else if !s.wifi.ap.is_empty() && !last.wifi.ap.is_empty() && s.wifi.ap != last.wifi.ap
            {
                alerts.push("Access point changed".into())
            }
            if let (Some(a), Some(b)) = (s.wifi.strength, last.wifi.strength) {
                let level = if s.wifi.unit == "dBm" { -75 } else { 35 };
                if a <= level && b > level {
                    alerts.push("Weak Wi-Fi signal".into())
                }
                if a > level && b <= level {
                    alerts.push("Wi-Fi signal recovered".into())
                }
            }
            if s.gw == last.gw && s.gw.is_some() {
                match (last.rtt, s.rtt) {
                    (Some(_), None) => alerts.push("Gateway did not reply".into()),
                    (None, Some(_)) => alerts.push("Gateway replies resumed".into()),
                    (Some(a), Some(b)) if b.saturating_sub(a) >= 30 => {
                        alerts.push(format!("Gateway latency rose from {a} to {b} ms"))
                    }
                    _ => {}
                }
            }
            for msg in alerts {
                self.event(t, msg)
            }
        } else {
            self.event(t, "Monitoring started".into())
        }
        self.samples.push_back(s);
        if self.samples.len() > 120 {
            self.samples.pop_front();
        }
    }
}
pub enum Update {
    Sample(Box<Sample>, Option<[u64; 2]>),
    History(Usage),
    Probe([Ping; 3]),
}
pub enum Command {
    Interval(u64),
    Test,
    Stop,
}
pub fn aggregate(h: &Usage, now: u64, step: u64, n: usize) -> Vec<[u64; 2]> {
    let mut out = vec![[0u64; 2]; n];
    for (&t, v) in h.range((now / step).saturating_sub(n as u64) * step..=now) {
        let back = (now / step - t / step) as usize;
        if back < n {
            for i in 0..2 {
                out[n - 1 - back][i] = out[n - 1 - back][i].saturating_add(v[i])
            }
        }
    }
    out
}
pub fn record(h: &mut Usage, t: u64, v: [u64; 2]) {
    let b = h.entry(t / 900 * 900).or_default();
    for i in 0..2 {
        b[i] = b[i].saturating_add(v[i]);
    }
}
fn delta(old: &Counters, new: &Counters) -> Option<[u64; 2]> {
    let mut result = None;
    for (k, b) in new {
        if let Some(a) = old.get(k) {
            if b[0] >= a[0] && b[1] >= a[1] {
                let v = result.get_or_insert([0u64; 2]);
                for i in 0..2 {
                    v[i] += b[i] - a[i]
                }
            }
        }
    }
    result
}
pub fn home() -> std::path::PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(std::path::PathBuf::from)
        .unwrap_or_default()
        .join(".cellscope")
}
fn simulate(i: u64, t: u64) -> Sample {
    Sample {
        time: t,
        gw: Some(Ipv4Addr::new(192, 168, 1, 1)),
        local: Some(Ipv4Addr::new(192, 168, 1, 42)),
        names: "en0".into(),
        wifi: Wifi {
            ssid: "Studio".into(),
            channel: "44 (5 GHz)".into(),
            unit: "dBm".into(),
            strength: Some(-46),
            noise: Some(-90),
            rate: "866".into(),
            phy: "802.11ax".into(),
            ap: String::new(),
        },
        rtt: Some([4, 6, 5, 4, 5, 8, 3, 4][i as usize % 8]),
        speed: Some([
            6. + (i as f64 * 0.25).sin() * 3.
                + (i * 7 % 13) as f64 * 0.27
                + if i % 27 < 4 { 7. } else { 0. },
            1. + (i * 13 % 17) as f64 * 0.12,
        ]),
        saved: true,
    }
}
pub fn start(
    ctx: Context,
    demo: bool,
) -> (Sender<Command>, Receiver<Update>, thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    let (send, recv) = mpsc::channel();
    let worker = thread::spawn(move || {
        let path = home();
        let file = path.join("usage.json");
        let mut usage = Usage::new();
        let mut saved = true;
        if demo {
            for i in 0..720 {
                record(
                    &mut usage,
                    now() - i * 3600,
                    [
                        ((i * 53 % 91) + 31) * 10000000,
                        (i * 37 % 23 + 3) * 10000000,
                    ],
                )
            }
        } else {
            match fs::read(&file) {
                Ok(bytes) => match serde_json::from_slice(&bytes) {
                    Ok(data) => usage = data,
                    Err(_) => saved = false,
                },
                Err(e) => saved = e.kind() == std::io::ErrorKind::NotFound,
            }
        }
        if send.send(Update::History(usage.clone())).is_err() {
            return;
        }
        let mut i = 0;
        let mut interval = 3;
        let mut prev = Counters::new();
        let mut stamp = Instant::now();
        let mut gw = None;
        let mut wifi = Wifi::default();
        let mut last_write = now();
        let mut dirty = false;
        let mut check = 0;
        let mut round: Option<usize> = None;
        loop {
            let begin = Instant::now();
            let (s, bytes) = if demo {
                let s = simulate(i, now());
                let b = s
                    .speed
                    .map(|v| v.map(|x| (x * 125000. * interval as f64) as u64));
                (s, b)
            } else {
                if now() >= check {
                    gw = crate::gateway();
                    wifi = crate::network::wifi();
                    check = now() + 24;
                }
                let current = counters();
                let elapsed = stamp.elapsed().as_secs_f64();
                stamp = Instant::now();
                let bytes = delta(&prev, &current).filter(|_| (0.1..30.).contains(&elapsed));
                prev = current;
                let speed = bytes.map(|v| v.map(|b| b as f64 / 125000. / elapsed));
                let rtt = gw.and_then(ping);
                (
                    Sample {
                        time: now(),
                        gw,
                        local: gw.and_then(local_ip),
                        names: prev.keys().cloned().collect::<Vec<_>>().join(", "),
                        wifi: wifi.clone(),
                        rtt,
                        speed,
                        saved,
                    },
                    bytes,
                )
            };
            if let Some(v) = bytes {
                record(&mut usage, s.time, v);
                dirty = true
            }
            let gateway = s.gw;
            if send.send(Update::Sample(Box::new(s), bytes)).is_err() {
                break;
            }
            ctx.request_repaint();
            if let Some(j) = round {
                let row = if demo {
                    crate::demo_row(j % 12)
                } else {
                    thread::scope(|scope| {
                        let a = scope.spawn(|| ping(Ipv4Addr::new(1, 1, 1, 1)));
                        let b = scope.spawn(|| ping(Ipv4Addr::new(8, 8, 8, 8)));
                        [
                            gateway.and_then(ping),
                            a.join().unwrap_or(None),
                            b.join().unwrap_or(None),
                        ]
                    })
                };
                if send.send(Update::Probe(row)).is_err() {
                    break;
                }
                ctx.request_repaint();
                round = if j < 29 { Some(j + 1) } else { None };
            }
            i += 1;
            let period = if round.is_some() { 1 } else { interval };
            let stop = match rx
                .recv_timeout(Duration::from_secs(period).saturating_sub(begin.elapsed()))
            {
                Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => true,
                Ok(Command::Interval(v)) => {
                    interval = v;
                    false
                }
                Ok(Command::Test) => {
                    round = Some(0);
                    false
                }
                _ => false,
            };
            if !demo && saved && dirty && (stop || now().saturating_sub(last_write) >= 30) {
                usage.retain(|k, _| now().saturating_sub(*k) < 400 * 86400);
                let temp = path.join(format!("usage-{}.tmp", std::process::id()));
                saved = fs::create_dir_all(&path)
                    .and_then(|_| fs::write(&temp, serde_json::to_vec(&usage)?))
                    .and_then(|_| fs::rename(temp, &file))
                    .is_ok();
                last_write = now();
                dirty = false
            }
            if stop {
                break;
            }
        }
    });
    (tx, recv, worker)
}
pub fn demo_samples(state: &mut State) {
    for i in 0..90 {
        state.push(simulate(i, now() - (90 - i) * 3))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rollups() {
        let mut h = Usage::new();
        record(&mut h, 901, [5, 7]);
        record(&mut h, 1000, [8, 9]);
        record(&mut h, 1801, [1, 3]);
        assert_eq!(aggregate(&h, 1802, 900, 2), [[13, 16], [1, 3]]);
    }
    #[test]
    fn resets() {
        assert_eq!(
            delta(
                &Counters::from([("a".into(), [3, 5])]),
                &Counters::from([("a".into(), [1, 2])])
            ),
            None
        )
    }
    #[test]
    fn changes() {
        let mut st = State::default();
        st.push(simulate(1, 1));
        let mut s = simulate(2, 2);
        s.rtt = None;
        st.push(s);
        st.push(simulate(3, 3));
        assert_eq!(st.events.len(), 3)
    }
}
