mod modem;
use modem::{Driver, KEYS};
use std::{
    fs::File,
    io::{self, Write},
    net::Ipv4Addr,
    process::Command,
    thread,
    time::{Duration as D, Instant, SystemTime, UNIX_EPOCH},
};
type Ping = Option<u32>;
#[cfg(windows)]
fn ping(ip: Ipv4Addr) -> Ping {
    #[link(name = "iphlpapi")]
    unsafe extern "system" {
        fn IcmpCreateFile() -> isize;
        fn IcmpCloseHandle(h: isize) -> i32;
        fn IcmpSendEcho(
            h: isize,
            ip: u32,
            data: *const u8,
            len: u16,
            opts: *const u8,
            reply: *mut u64,
            size: u32,
            timeout: u32,
        ) -> u32;
    }
    let mut buf = [0u64; 128];
    // Windows ICMP_ECHO_REPLY starts with Address, Status, RoundTripTime (DWORDs).
    unsafe {
        let h = IcmpCreateFile();
        if h == -1 {
            return None;
        }
        let n = IcmpSendEcho(
            h,
            u32::from_ne_bytes(ip.octets()),
            b"test".as_ptr(),
            4,
            std::ptr::null(),
            buf.as_mut_ptr(),
            1024,
            850,
        );
        IcmpCloseHandle(h);
        (n > 0 && buf[0] >> 32 == 0 && buf[0] as u32 == u32::from_ne_bytes(ip.octets()))
            .then_some(buf[1] as u32)
    }
}
#[cfg(not(windows))]
fn ping(ip: Ipv4Addr) -> Ping {
    let wait = if cfg!(target_os = "macos") {
        "1000"
    } else {
        "1"
    };
    let o = Command::new("ping")
        .env("LC_ALL", "C")
        .args(["-n", "-c", "1", "-W", wait, &ip.to_string()])
        .output()
        .ok()?;
    if !o.status.success() {
        return None;
    }
    parse_ping(&String::from_utf8_lossy(&o.stdout))
}
#[cfg(any(not(windows), test))]
fn parse_ping(text: &str) -> Ping {
    text.replace("time<", "time=")
        .split("time=")
        .nth(1)?
        .split_whitespace()
        .next()?
        .parse::<f64>()
        .ok()
        .map(|x| x.round() as u32)
}
#[cfg(any(not(windows), test))]
fn route(text: &str) -> Option<Ipv4Addr> {
    text.lines().find_map(|l| {
        let mut words = l.split_whitespace();
        match words.next()? {
            "gateway:" => oip(words.next()?),
            "default" if words.next() == Some("via") => oip(words.next()?),
            _ => None,
        }
    })
}
#[cfg(not(windows))]
fn gateway() -> Option<Ipv4Addr> {
    let o = if cfg!(target_os = "macos") {
        Command::new("/sbin/route")
            .args(["-n", "get", "default"])
            .output()
    } else {
        Command::new("ip")
            .args(["-4", "route", "show", "default"])
            .output()
    }
    .ok()?;
    route(&String::from_utf8_lossy(&o.stdout))
}
#[cfg(windows)]
fn gateway() -> Option<Ipv4Addr> {
    let o=Command::new("powershell.exe").args(["-NoProfile","-NonInteractive","-Command","(Get-NetRoute -AddressFamily IPv4 -DestinationPrefix '0.0.0.0/0' | Sort-Object {$_.RouteMetric + $_.InterfaceMetric} | Select-Object -First 1).NextHop"]).output().ok()?;
    oip(&String::from_utf8_lossy(&o.stdout))
}
fn oip(s: &str) -> Option<Ipv4Addr> {
    s.trim().parse::<Ipv4Addr>().ok().filter(|i| i.is_private())
}
fn stats(data: &[Ping]) -> String {
    let mut a: Vec<_> = data.iter().flatten().copied().collect();
    if a.is_empty() {
        return "no replies".into();
    }
    a.sort_unstable();
    let p = |q: usize| a[(a.len() * q).div_ceil(100) - 1];
    let dif: Vec<_> = data
        .windows(2)
        .filter_map(|w| Some(w[0]?.abs_diff(w[1]?)))
        .collect();
    let j = if dif.is_empty() {
        "-".into()
    } else {
        format!("{:.1}", dif.iter().sum::<u32>() as f64 / dif.len() as f64)
    };
    format!(
        "median {} | p95 {} | max {} | mean RTT change {} ms | unanswered {}/{}",
        p(50),
        p(95),
        a.last().unwrap(),
        j,
        data.len() - a.len(),
        data.len()
    )
}
fn input(prompt: &str) -> String {
    print!("{prompt} ");
    let _ = io::stdout().flush();
    let mut s = String::new();
    let _ = io::stdin().read_line(&mut s);
    s.trim().into()
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
const VERSION: &str = env!("CARGO_PKG_VERSION");

fn demo_row(i: usize) -> [Ping; 3] {
    let external = [15, 16, 14, 17, 15, 112, 84, 18, 16, 15, 14, 16][i];
    [
        Some(1),
        Some(external),
        if i == 5 { None } else { Some(external + 2) },
    ]
}

fn run() -> io::Result<()> {
    println!("CellScope {VERSION} | Network diagnostics");
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mode = match args.as_slice() {
        [] => "",
        [flag] => flag.as_str(),
        _ => return Err(io::Error::other("Use one option at a time. See --help.")),
    };
    match mode {
        "--help" | "-h" => {
            println!(
                "Usage: cellscope [--quick | --demo | --version | --help]\nNo options    Interactive setup with optional cellular signal readings\n--quick       30 live samples on the current network, saved to CSV\n--demo        Offline simulation with no network access or file output"
            );
            return Ok(());
        }
        "--version" | "-V" => return Ok(()),
        "--quick" | "--demo" | "" => {}
        _ => return Err(io::Error::other("Unknown option. See --help.")),
    }
    let demo = mode == "--demo";
    let interactive = mode.is_empty();
    let mut ip = if demo { None } else { gateway() };
    if interactive {
        let guess = ip
            .map(|v| v.to_string())
            .unwrap_or_else(|| "external targets only".into());
        let addr = input(&format!("Router IPv4 [{guess}] or '-' to skip the router:"));
        if addr == "-" {
            ip = None
        } else if !addr.is_empty() {
            ip = Some(
                oip(&addr)
                    .ok_or_else(|| io::Error::other("Enter a private IPv4 address or '-'."))?,
            )
        }
    }
    let n = if demo {
        12
    } else if interactive {
        let raw = input("Number of samples [300, about one per second]:");
        if raw.is_empty() {
            300
        } else {
            raw.parse::<usize>()
                .ok()
                .filter(|v| (1..=86400).contains(v))
                .ok_or_else(|| io::Error::other("Enter a sample count between 1 and 86400."))?
        }
    } else {
        30
    };
    #[cfg(not(windows))]
    if !demo
        && Command::new("ping")
            .args(["-n", "-c", "1", "127.0.0.1"])
            .output()
            .map_or(true, |o| !o.status.success())
    {
        return Err(io::Error::other(
            "Cannot run ping. Check ICMP permissions and the ping utility (iputils-ping on Debian or Ubuntu).",
        ));
    }
    let driver = if interactive && ip.is_some() {
        match input("Optional cellular readings [Enter = ping only, 1 = ZTE, 2 = Huawei HiLink]:")
            .as_str()
        {
            "1" => Some(Driver::Zte),
            "2" => Some(Driver::Huawei),
            "" | "0" => None,
            _ => return Err(io::Error::other("Invalid selection. Choose 0, 1 or 2.")),
        }
    } else {
        None
    };
    let mut out: Box<dyn Write> = if demo {
        println!("OFFLINE DEMO | Simulated router and internet replies. No CSV will be saved.");
        Box::new(io::sink())
    } else {
        if let Some(router) = ip {
            println!("Router: {router}")
        } else {
            println!("Skipping router. Only external targets will be measured.")
        }
        let file = format!("cellscope-{}.csv", now());
        let writer = File::create_new(&file)?;
        println!("Saving {file} | Ctrl+C to stop");
        Box::new(writer)
    };
    writeln!(
        out,
        "unix_s,modem_ms,cloudflare_ms,google_ms,radio_sample,{},cell_change",
        KEYS.join(",")
    )?;
    println!("Round-trip time in ms | - = no reply or skipped");
    let hosts = [
        ip,
        Some(Ipv4Addr::new(1, 1, 1, 1)),
        Some(Ipv4Addr::new(8, 8, 8, 8)),
    ];
    let mut data: [Vec<Ping>; 3] = Default::default();
    let mut last: [String; 2] = Default::default();
    let mut changes = 0;
    let mut enabled = driver.is_some();
    for i in 0..n {
        let t = Instant::now();
        let ts = now();
        let sample = enabled && i % 5 == 0;
        let (r, sig) = if demo {
            (demo_row(i), None)
        } else {
            thread::scope(|s| {
                let handles = hosts.map(|x| s.spawn(move || x.and_then(ping)));
                let sig = if sample {
                    driver.and_then(|d| ip.and_then(|addr| d.read(addr)))
                } else {
                    None
                };
                (handles.map(|h| h.join().unwrap_or(None)), sig)
            })
        };
        if i == 0 && sample && sig.is_none() {
            println!("No signal data available. Continuing with ping only.");
            enabled = false
        }
        let mut fields = sig.unwrap_or_else(|| vec![String::new(); KEYS.len()]);
        let mut change = false;
        for (prev, new) in last.iter_mut().zip(&fields[1..3]) {
            if !new.is_empty() && new != "0" {
                change |= !prev.is_empty() && prev != new;
                prev.clone_from(new);
            }
        }
        fields[1].clear();
        fields[2].clear();
        if change {
            changes += 1
        }
        let ms = r.map(|v| v.map(|x| x.to_string()).unwrap_or_default());
        writeln!(
            out,
            "{ts},{},{},{},{}",
            ms.join(","),
            sample as u8,
            fields.join(","),
            change as u8
        )?;
        for (v, x) in data.iter_mut().zip(r) {
            v.push(x)
        }
        let [a, b, c] = ms.map(|v| if v.is_empty() { "-".into() } else { v });
        println!(
            "{:4}/{n}   Router {a:>4}    1.1.1.1 {b:>4}    8.8.8.8 {c:>4}  {}",
            i + 1,
            if change { "CELL ID CHANGED" } else { "" }
        );
        if sample {
            for (k, v) in KEYS.iter().zip(fields) {
                if !v.is_empty() {
                    print!("{k}={v}  ")
                }
            }
            println!()
        }
        if !demo && i + 1 < n {
            thread::sleep(D::from_secs(1).saturating_sub(t.elapsed()))
        }
    }
    for (h, v) in hosts.iter().zip(data.iter()) {
        if let Some(addr) = h {
            println!("{addr}  {}", stats(v))
        } else if demo {
            println!("Router  {}", stats(v))
        }
    }
    if demo {
        println!(
            "Simulated example: the router stayed stable while both public targets spiked. Check the upstream connection in a live test."
        );
    }
    if driver.is_none() {
        return Ok(());
    }
    if last.iter().all(String::is_empty) {
        println!("No cell ID was available.")
    } else {
        println!("Samples with a cell ID change: {changes}")
    }
    Ok(())
}
fn main() {
    let result = run();
    if let Err(e) = &result {
        eprintln!("Error: {e}")
    }
    #[cfg(windows)]
    if std::env::args().len() == 1 {
        input("Press Enter to close");
    }
    if result.is_err() {
        std::process::exit(1)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::modem::parse;
    #[test]
    fn simulated_latency() {
        let samples: Vec<_> = (0..12).map(demo_row).collect();
        assert!(samples.iter().all(|r| r[0] == Some(1)));
        assert_eq!(samples.iter().filter(|r| r[2].is_none()).count(), 1);
    }
    #[test]
    fn routes() {
        assert_eq!(
            route("default via 192.168.8.1 dev eth0"),
            oip("192.168.8.1")
        );
        assert_eq!(
            route("route to: default\n  gateway: 10.0.0.1"),
            oip("10.0.0.1")
        );
        assert!(route("default dev tun0").is_none())
    }
    #[test]
    fn icmp() {
        assert_eq!(parse_ping("bytes time=12.55 ms"), Some(13));
        assert_eq!(parse_ping("timeout"), None)
    }
    #[test]
    fn hilink() {
        let d = Driver::Huawei
            .decode("<response><cell_id>123</cell_id><rsrp>-90dBm</rsrp></response>")
            .unwrap();
        assert_eq!(d[1], "123");
        assert_eq!(d[4], "-90dBm");
        assert!(
            Driver::Huawei
                .decode("<error><code>1</code></error>")
                .is_none()
        )
    }
    #[test]
    fn values() {
        let v = parse(r#"{"cell_id":"00AB","lte_rsrp":-92,"imei":"x"}"#).unwrap();
        assert_eq!(v[1], "00AB");
        assert_eq!(v[4], "-92");
        assert!(!v.contains(&"x".into()))
    }
    #[test]
    fn denied() {
        assert!(parse("<html>").is_none());
        assert!(parse(r#"{"cell_id":"=cmd()"}"#).is_none())
    }
    #[test]
    fn private() {
        assert!(oip("192.168.1.1").is_some());
        assert!(oip("8.8.8.8").is_none())
    }
    #[test]
    fn metrics() {
        assert!(
            stats(&[Some(1), Some(5), None, Some(100)])
                .contains("median 5 | p95 100 | max 100 | mean RTT change 4.0")
        );
        assert_eq!(stats(&[None]), "no replies")
    }
}
