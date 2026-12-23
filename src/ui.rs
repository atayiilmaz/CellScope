use crate::Ping;
use std::io::{self, IsTerminal, Write};

pub type History = [Vec<Ping>; 3];
const TARGETS: [&str; 3] = ["Router", "1.1.1.1", "8.8.8.8"];
const RULE: &str = "────────────────────────────────────────────────────────────────────";
fn ms(x: Ping) -> String {
    x.map_or_else(|| "-".into(), |v| v.to_string())
}

pub fn live_terminal() -> bool {
    io::stdout().is_terminal()
        && std::env::var("TERM").as_deref() != Ok("dumb")
        && (!cfg!(windows)
            || std::env::var_os("WT_SESSION").is_some()
            || std::env::var_os("TERM").is_some())
}

pub fn table_header() {
    println!(
        "\n{:<13}{:>11}{:>14}{:>14}  Event",
        "Sample", "Router ms", "1.1.1.1 ms", "8.8.8.8 ms"
    );
    println!("{RULE}");
}
pub fn row(i: usize, n: usize, r: [Ping; 3], change: bool) {
    let [a, b, c] = r.map(ms);
    println!(
        "{:<13}{a:>11}{b:>14}{c:>14}  {}",
        format!("{i}/{n}"),
        if change { "Cell changed" } else { "" }
    );
}

fn trend(data: &[Ping]) -> String {
    data.iter()
        .skip(data.len().saturating_sub(24))
        .map(|x| match x {
            None => '×',
            Some(0..=4) => '▁',
            Some(5..=9) => '▂',
            Some(10..=19) => '▃',
            Some(20..=39) => '▄',
            Some(40..=59) => '▅',
            Some(60..=99) => '▆',
            Some(100..=149) => '▇',
            _ => '█',
        })
        .collect()
}

// Only redraw on a sample. Leave the terminal in normal input mode.
pub fn dashboard(data: &History, router: bool, n: usize) -> io::Result<()> {
    let i = data[1].len();
    let color = std::env::var_os("NO_COLOR").is_none();
    let (accent, reset) = if color {
        ("\x1b[1;36m", "\x1b[0m")
    } else {
        ("", "")
    };
    let mut screen = String::with_capacity(650);
    if i > 1 {
        screen.push_str("\x1b[6A")
    }
    let mut line = |s: String| {
        screen.push_str("\r\x1b[2K");
        screen.push_str(&s);
        screen.push('\n')
    };
    line(format!(
        "{accent}CELLSCOPE   /   LIVE{reset}                 {i}/{n} samples"
    ));
    line(format!(
        "{:<12}{:>8}{:>8}{:>8}    Last 24 samples",
        "Target", "Now", "Peak", "Missed"
    ));
    for (k, v) in data.iter().enumerate() {
        if k == 0 && !router {
            line("Router       skipped".into());
            continue;
        }
        line(format!(
            "{:<12}{:>8}{:>8}{:>8}    {accent}{}{reset}",
            TARGETS[k],
            ms(v.last().copied().flatten()),
            ms(v.iter().rev().take(24).flatten().max().copied()),
            v.iter().rev().take(24).filter(|x| x.is_none()).count(),
            trend(v)
        ));
    }
    line("RTT in ms   |   Peak and missed over last 24   |   × no reply".into());
    let mut out = io::stdout().lock();
    out.write_all(screen.as_bytes())?;
    out.flush()
}

#[derive(Debug, Default)]
pub(crate) struct Metrics {
    pub median: Ping,
    pub p95: Ping,
    pub peak: Ping,
    pub change: Option<f64>,
    pub missed: usize,
    pub spikes: usize,
}
impl Metrics {
    pub fn from(v: &[Ping]) -> Self {
        let mut a: Vec<_> = v.iter().flatten().copied().collect();
        let missed = v.len() - a.len();
        if a.is_empty() {
            return Self {
                missed,
                ..Self::default()
            };
        }
        a.sort_unstable();
        let median = a[(a.len() - 1) / 2];
        let (sum, count) = v
            .windows(2)
            .filter_map(|w| Some(w[0]?.abs_diff(w[1]?)))
            .fold((0u64, 0usize), |(s, n), x| (s + x as u64, n + 1));
        Self {
            median: Some(median),
            p95: Some(a[(a.len() * 95).div_ceil(100) - 1]),
            peak: a.last().copied(),
            change: (count > 0).then(|| sum as f64 / count as f64),
            missed,
            spikes: a
                .iter()
                .filter(|&&x| x.saturating_sub(median) >= 30)
                .count(),
        }
    }
}

pub(crate) fn assessment(m: &[Metrics; 3], n: usize) -> (&'static str, &'static str) {
    let public = &m[1..];
    if public.iter().all(|v| v.median.is_none()) {
        return (
            "NO PUBLIC REPLIES",
            "Check connectivity and ICMP filtering before repeating the test.",
        );
    }
    if public.iter().any(|v| v.median.is_none()) {
        return (
            "PARTIAL DATA",
            "One public target did not reply. Check another network or rerun.",
        );
    }
    if n < 10 || public.iter().any(|v| n - v.missed < 5) {
        return (
            "LIMITED DATA",
            "Collect more replies before drawing conclusions.",
        );
    }
    if public
        .iter()
        .any(|v| v.missed > 0 || v.spikes > 0 || v.change.is_some_and(|x| x >= 10.0))
    {
        return (
            "VARIABLE",
            "Repeat at idle and under load. Compare the two public targets.",
        );
    }
    if public.iter().all(|v| v.median.is_some_and(|x| x >= 100)) {
        return (
            "HIGH LATENCY",
            "Compare against a closer endpoint or try a different connection.",
        );
    }
    (
        "STABLE",
        "Both public targets replied consistently during this sample.",
    )
}

pub fn report(data: &History, router: bool, demo: bool) {
    let m = data.each_ref().map(|v| Metrics::from(v));
    let n = data[1].len();
    let (status, tip) = assessment(&m, n);
    println!(
        "\nNETWORK REPORT  /  {status}  /  {n} samples{}",
        if demo { "  /  SIMULATED" } else { "" }
    );
    println!("{RULE}");
    println!(
        "{:<11}{:>8}{:>7}{:>7}{:>10}{:>8}{:>15}",
        "Target", "Median", "P95", "Max", "RTT diff", "Spikes", "Missed"
    );
    for (k, v) in m.iter().enumerate() {
        if k == 0 && !router {
            continue;
        }
        let diff = v.change.map_or_else(|| "-".into(), |x| format!("{x:.1}"));
        println!(
            "{:<11}{:>8}{:>7}{:>7}{diff:>10}{:>8}{:>15}",
            TARGETS[k],
            ms(v.median),
            ms(v.p95),
            ms(v.peak),
            v.spikes,
            format!(
                "{}/{} ({:.1}%)",
                v.missed,
                n,
                100. * v.missed as f64 / n as f64
            )
        );
    }
    println!("{RULE}\nTimes in ms. Spikes are at least 30 ms above each target's median.");
    println!("\nDiagnostics\n  {tip}");
    if !router || m[0].median.is_none() {
        println!("  No router baseline. A local comparison is unavailable.")
    } else {
        let elevated = |k: usize, i: usize, limit: u32| matches!((data[k][i],m[k].median),(Some(x),Some(y)) if x.saturating_sub(y)>=limit);
        let shared: Vec<_> = (0..n)
            .filter(|&i| elevated(1, i, 30) && elevated(2, i, 30))
            .collect();
        let local = shared.iter().filter(|&&i| elevated(0, i, 10)).count();
        let flat = shared
            .iter()
            .filter(|&&i| data[0][i].is_some() && !elevated(0, i, 10))
            .count();
        if local > 0 {
            println!(
                "  Shared external spikes with rising router latency: {local}.\n  Check local traffic and compare Wi-Fi with Ethernet."
            )
        }
        if flat > 0 {
            println!(
                "  Shared external spikes with steady router: {flat}.\n  Check upstream load and repeat on another connection."
            )
        }
        if m[0].missed > 0 {
            println!("  Router replies were incomplete. ICMP may be rate-limited.")
        }
        if m[0].p95.is_some_and(|x| x >= 10) && local == 0 {
            println!(
                "  Router P95 reached 10 ms or more. Compare near the access point\n  or over Ethernet to check the local link."
            )
        }
    }
    if m[1..].iter().any(|v| v.missed > 0) {
        println!("  Unanswered ICMP probes alone do not establish game packet loss.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gaps() {
        let m = Metrics::from(&[Some(1), Some(5), None, Some(100)]);
        assert_eq!(
            (m.median, m.p95, m.peak, m.change, m.spikes, m.missed),
            (Some(5), Some(100), Some(100), Some(4.), 1, 1)
        );
    }
    #[test]
    fn quality() {
        let mut m = [Metrics::default(), Metrics::default(), Metrics::default()];
        assert_eq!(assessment(&m, 30).0, "NO PUBLIC REPLIES");
        m[1] = Metrics::from(&[Some(15); 30]);
        assert_eq!(assessment(&m, 30).0, "PARTIAL DATA");
        m[2] = Metrics::from(&[Some(20); 30]);
        assert_eq!(assessment(&m, 30).0, "STABLE");
        m[2].missed = 1;
        assert_eq!(assessment(&m, 30).0, "VARIABLE");
    }
    #[test]
    fn window() {
        assert_eq!(trend(&[Some(5); 40]).chars().count(), 24);
        assert_eq!(trend(&[None, Some(3), Some(150)]), "×▁█");
    }
}
