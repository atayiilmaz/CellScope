use crate::{
    VERSION,
    monitor::*,
    network::Wifi,
    now,
    ui::{Metrics, assessment},
};
use eframe::egui::{
    self, Align2, Color32 as C, FontId, Pos2, Rect, Sense, Stroke, Ui, pos2 as pt, vec2,
};
use std::{
    io::{self, Write},
    sync::mpsc::{Receiver, Sender},
};
const NAV: C = C::from_rgb(15, 37, 50);
const INK: C = C::from_rgb(22, 48, 63);
const GRAY: C = C::from_rgb(86, 109, 124);
const ACC: C = C::from_rgb(0, 132, 116);
const BLUE: C = C::from_rgb(79, 99, 211);
const MINT: C = C::from_rgb(87, 229, 193);
const BG: C = C::from_rgb(242, 246, 248);
const LINE: C = C::from_rgb(220, 230, 235);
const WHITE: C = C::WHITE;
const PAGES: [&str; 6] = [
    "Overview",
    "Measurements",
    "Diagnostics",
    "Usage",
    "Events",
    "Settings",
];
struct App {
    worker: Option<std::thread::JoinHandle<()>>,
    state: State,
    tx: Sender<Command>,
    rx: Receiver<Update>,
    page: usize,
    span: usize,
    interval: u64,
    demo: bool,
    metric: usize,
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pt(x, y), vec2(w, h))
}
fn label(ui: &Ui, x: f32, y: f32, v: impl ToString, size: f32, color: C) {
    ui.painter().text(
        pt(x, y),
        Align2::LEFT_CENTER,
        v.to_string(),
        FontId::proportional(size),
        color,
    );
}
fn right(ui: &Ui, x: f32, y: f32, v: impl ToString, size: f32, color: C) {
    ui.painter().text(
        pt(x, y),
        Align2::RIGHT_CENTER,
        v.to_string(),
        FontId::proportional(size),
        color,
    );
}
fn boxfill(ui: &Ui, r: Rect, c: C) {
    ui.painter().rect_filled(r, 10, c);
}
fn card(ui: &Ui, r: Rect) {
    boxfill(ui, r, LINE);
    boxfill(ui, r.shrink(1.), WHITE);
}
fn dot(ui: &Ui, x: f32, y: f32, c: C) {
    ui.painter().circle_filled(pt(x, y), 3.6, c);
}
fn line(ui: &Ui, a: Pos2, b: Pos2, c: C, width: f32) {
    ui.painter().line_segment([a, b], Stroke::new(width, c));
}
fn button(ui: &mut Ui, r: Rect, title: &str, on: bool) -> bool {
    let response = ui
        .interact(r, ui.id().with(title), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    boxfill(
        ui,
        r,
        if on {
            ACC
        } else if response.hovered() {
            LINE
        } else {
            BG
        },
    );
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        title,
        FontId::proportional(14.),
        if on { WHITE } else { INK },
    );
    response.clicked()
}
fn icon(ui: &Ui, x: f32, y: f32, k: usize, c: C) {
    let p = ui.painter();
    let s = Stroke::new(1.6, c);
    let path = |a: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            a.iter().map(|&(u, v)| pt(x + u, y + v)).collect(),
            s,
        ));
    };
    match k {
        0 => {
            for i in 0..4 {
                p.rect_stroke(
                    rect(x + (i % 2) as f32 * 10., y + (i / 2) as f32 * 10., 7., 7.),
                    2,
                    s,
                    egui::StrokeKind::Inside,
                );
            }
        }
        1 => path(&[
            (0., 9.),
            (4., 9.),
            (7., 1.),
            (11., 16.),
            (14., 9.),
            (18., 9.),
        ]),
        2 => {
            p.circle_stroke(pt(x + 7., y + 7.), 6., s);
            path(&[(12., 12.), (17., 17.)]);
        }
        3 => {
            for i in 0..3 {
                let a = x + 3. + i as f32 * 6.;
                line(ui, pt(a, y + 16.), pt(a, y + [8., 0., 5.][i]), c, 3.)
            }
        }
        4 => {
            for i in 0..3 {
                let a = y + 2. + i as f32 * 6.;
                line(ui, pt(x + 6., a), pt(x + 17., a), c, 1.5);
                p.circle_filled(pt(x + 1., a), 1.3, c);
            }
        }
        _ => {
            for i in 0..2 {
                let a = y + 4. + i as f32 * 9.;
                let b = x + 5. + i as f32 * 7.;
                line(ui, pt(x, a), pt(b - 3., a), c, 1.5);
                line(ui, pt(b + 3., a), pt(x + 18., a), c, 1.5);
                p.circle_stroke(pt(b, a), 2.7, s);
            }
        }
    }
}
fn ms(v: Option<u32>) -> String {
    v.map_or("—".into(), |v| format!("{v} ms"))
}
fn rate(v: Option<f64>) -> String {
    v.map_or("—".into(), |v| format!("{v:.2}"))
}
fn bytes(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.2} GB", n as f64 / 1e9)
    } else {
        format!("{:.2} MB", n as f64 / 1e6)
    }
}
fn signal(w: &Wifi) -> String {
    w.strength.map_or("—".into(), |v| format!("{v} {}", w.unit))
}
fn time(t: u64) -> String {
    format!("{:02}:{:02}:{:02}", t / 3600 % 24, t / 60 % 60, t % 60)
}
fn tile(ui: &Ui, r: Rect, title: &str, val: &str, detail: &str, c: C) {
    card(ui, r);
    dot(ui, r.left() + 20., r.top() + 24., c);
    label(ui, r.left() + 31., r.top() + 24., title, 14., GRAY);
    label(ui, r.left() + 16., r.top() + 57., val, 26., INK);
    label(ui, r.left() + 16., r.top() + 88., detail, 12., GRAY);
}
fn table(ui: &Ui, r: Rect, title: &str, rows: &[(&str, String)]) {
    card(ui, r);
    label(ui, r.left() + 18., r.top() + 24., title, 18., INK);
    let h = (r.height() - 52.) / rows.len() as f32;
    for (i, (key, val)) in rows.iter().enumerate() {
        let y = r.top() + 44. + i as f32 * h;
        line(ui, pt(r.left() + 18., y), pt(r.right() - 18., y), LINE, 1.);
        label(ui, r.left() + 18., y + h / 2., key, 14., GRAY);
        let v = if val.is_empty() { "—" } else { val };
        let p = ui.painter().with_clip_rect(Rect::from_min_max(
            pt(r.left() + 123., y),
            pt(r.right() - 12., y + h),
        ));
        let g = p.text(
            pt(r.right() - 18., y + h / 2.),
            Align2::RIGHT_CENTER,
            v,
            FontId::proportional(14.),
            INK,
        );
        if g.left() < r.left() + 123. && ui.rect_contains_pointer(g.intersect(r)) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Help);
        }
    }
}
type Point = [Option<f64>; 2];
fn plot(
    ui: &Ui,
    r: Rect,
    values: &[Point],
    title: &str,
    keys: [&str; 2],
    limits: [&str; 2],
    bars: bool,
) {
    card(ui, r);
    let x = r.left();
    let y = r.top();
    label(ui, x + 19., y + 26., title, 18., INK);
    for (j, c) in [ACC, BLUE].iter().enumerate() {
        if !keys[j].is_empty() {
            let left = r.right() - [232., 111.][j];
            dot(ui, left, y + 26., *c);
            label(ui, left + 11., y + 26., keys[j], 13., GRAY);
        }
    }
    let g = rect(x + 62., y + 61., r.width() - 89., r.height() - 101.);
    let peak = values
        .iter()
        .flatten()
        .flatten()
        .fold(0.0_f64, |a, b| a.max(*b));
    let max = if peak < 1. {
        (peak * 120.).ceil().max(1.) / 100.
    } else {
        (peak * 1.15).ceil()
    };
    for i in 0..5 {
        let f = i as f32 / 4.;
        let yy = g.bottom() - f * g.height();
        line(ui, pt(g.left(), yy), pt(g.right(), yy), LINE, 1.);
        let v = max * f as f64;
        right(
            ui,
            g.left() - 10.,
            yy,
            if max < 1. {
                format!("{v:.3}")
            } else if max < 10. {
                format!("{v:.1}")
            } else {
                format!("{v:.0}")
            },
            11.5,
            GRAY,
        )
    }
    label(ui, g.left(), g.bottom() + 20., limits[0], 12., GRAY);
    right(ui, g.right(), g.bottom() + 20., limits[1], 12., GRAY);
    if !values.iter().flatten().any(Option::is_some) {
        label(
            ui,
            g.center().x - 76.,
            g.center().y,
            "Waiting for readings…",
            15.,
            GRAY,
        );
        return;
    }
    let step = g.width() / values.len().max(1) as f32;
    for (j, color) in [ACC, BLUE].iter().enumerate() {
        let mut last = None;
        for (i, row) in values.iter().enumerate() {
            let Some(v) = row[j] else {
                last = None;
                continue;
            };
            let px = g.left() + (i as f32 + 0.5) * step;
            let py = g.bottom() - (v / max) as f32 * g.height();
            if bars {
                ui.painter().rect_filled(
                    rect(
                        px + (j as f32 - 1.) * step * 0.38,
                        py,
                        step * 0.34,
                        g.bottom() - py,
                    ),
                    2,
                    *color,
                );
            } else {
                if let Some(prev) = last {
                    line(ui, prev, pt(px, py), *color, 2.2)
                }
                if last.is_none() || i + 1 == values.len() {
                    dot(ui, px, py, *color)
                }
                last = Some(pt(px, py));
            }
        }
    }
    if let Some(pos) = ui.ctx().pointer_hover_pos().filter(|p| g.contains(*p)) {
        let idx = (((pos.x - g.left()) / step) as usize).min(values.len() - 1);
        let v = values[idx];
        line(ui, pt(pos.x, g.top()), pt(pos.x, g.bottom()), GRAY, 1.);
        let width = if keys[1].is_empty() { 90. } else { 167. };
        let left = (pos.x + 7.).min(g.right() - width);
        boxfill(ui, rect(left, g.top(), width, 29.), NAV);
        label(ui, left + 11., g.top() + 14., rate(v[0]), 13., MINT);
        if !keys[1].is_empty() {
            label(ui, left + 91., g.top() + 14., rate(v[1]), 13., WHITE)
        }
    }
}
fn export(h: &crate::ui::History) -> io::Result<String> {
    let dir = home();
    std::fs::create_dir_all(&dir)?;
    let name = format!("diagnostics-{}.csv", now());
    let mut f = std::fs::File::create_new(dir.join(&name))?;
    writeln!(f, "sample,gateway_ms,1.1.1.1_ms,8.8.8.8_ms")?;
    for i in 0..h[0].len() {
        let fields = h
            .each_ref()
            .map(|v| v[i].map(|n| n.to_string()).unwrap_or_default());
        writeln!(f, "{},{}", i + 1, fields.join(","))?
    }
    Ok(format!("Saved to ~/.cellscope/{name}"))
}
impl App {
    fn display(&mut self, ui: &mut Ui) {
        let area = ui.max_rect();
        let h = area.height();
        let width = area.width();
        let side = 198.;
        let x = side + 26.;
        let w = width - x - 26.;
        let y = 100.;
        let p = ui.painter().clone();
        p.rect_filled(rect(0., 0., side, h), 0, NAV);
        for (i, n) in [11., 20., 28., 16.].iter().enumerate() {
            p.rect_filled(rect(23. + i as f32 * 7., 53. - n, 4., *n), 2, MINT);
        }
        label(ui, 61., 39., "CellScope", 22., WHITE);
        label(ui, 23., 97., "WORKSPACE", 11., C::from_rgb(133, 163, 175));
        for (i, title) in PAGES.iter().enumerate() {
            let top = 119. + i as f32 * 49. + if i == 5 { 26. } else { 0. };
            let r = rect(12., top, side - 24., 42.);
            let b = ui
                .interact(r, ui.id().with(i), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if b.clicked() {
                self.page = i
            }
            let active = i == self.page;
            if active || b.hovered() {
                boxfill(
                    ui,
                    r,
                    if active {
                        C::from_rgb(31, 75, 83)
                    } else {
                        C::from_rgb(25, 52, 67)
                    },
                )
            }
            let c = if active {
                MINT
            } else {
                C::from_rgb(193, 212, 220)
            };
            icon(ui, 26., top + 12., i, c);
            label(
                ui,
                58.,
                top + 21.,
                title,
                15.,
                if active { WHITE } else { c },
            );
        }
        let empty = Sample::default();
        let st = &mut self.state;
        let latest = st.samples.back().unwrap_or(&empty);
        let local = latest
            .local
            .map(|v| v.to_string())
            .unwrap_or("Unavailable".into());
        let gateway = latest
            .gw
            .map(|v| v.to_string())
            .unwrap_or("Unavailable".into());
        line(
            ui,
            pt(22., h - 96.),
            pt(174., h - 96.),
            C::from_rgb(49, 78, 90),
            1.,
        );
        label(
            ui,
            23.,
            h - 70.,
            "LOCAL IPv4",
            11.,
            C::from_rgb(133, 163, 175),
        );
        label(ui, 23., h - 47., &local, 15., WHITE);
        label(
            ui,
            23.,
            h - 20.,
            format!("CellScope   v{VERSION}"),
            12.,
            C::from_rgb(133, 163, 175),
        );
        label(ui, x, 37., PAGES[self.page], 29., INK);
        label(
            ui,
            x,
            70.,
            [
                "Live traffic and local network quality",
                "Recent samples from this computer",
                "Compare the gateway with two public targets",
                "Traffic recorded while CellScope is running",
                "Network changes observed during this session",
                "Monitoring and data preferences",
            ][self.page],
            14.,
            GRAY,
        );
        let (status, color) = if self.demo {
            ("Demo mode", BLUE)
        } else if st.samples.is_empty() {
            ("Starting", GRAY)
        } else if latest.gw.is_none() {
            ("No gateway", GRAY)
        } else {
            ("Monitoring", ACC)
        };
        boxfill(ui, rect(x + w - 126., 24., 126., 32.), WHITE);
        dot(ui, x + w - 110., 40., color);
        label(ui, x + w - 98., 40., status, 14., color);
        if !latest.saved && !st.samples.is_empty() {
            right(ui, x + w, 72., "History unavailable", 13., BLUE)
        }
        let wifi = &latest.wifi;
        let history: Vec<_> = st.samples.iter().map(|s| s.rtt).collect();
        let m = Metrics::from(&history);
        let change = m.change.map_or("—".into(), |v| format!("{v:.1} ms"));
        let rates = || {
            st.samples
                .iter()
                .map(|s| s.speed.map_or([None, None], |v| v.map(Some)))
                .collect::<Vec<Point>>()
        };
        let window = format!("{} samples", st.samples.len());
        let tw = (w - 42.) / 4.;
        let title = |i: usize| rect(x + i as f32 * (tw + 14.), y, tw, 109.);
        let half = (w - 16.) / 2.;
        match self.page {
            0 => {
                tile(
                    ui,
                    title(0),
                    "Download",
                    &rate(latest.speed.map(|a| a[0])),
                    "Mbps",
                    ACC,
                );
                tile(
                    ui,
                    title(1),
                    "Upload",
                    &rate(latest.speed.map(|a| a[1])),
                    "Mbps",
                    BLUE,
                );
                tile(
                    ui,
                    title(2),
                    "Gateway",
                    &ms(latest.rtt),
                    "Round trip",
                    C::from_rgb(210, 130, 26),
                );
                tile(
                    ui,
                    title(3),
                    "Wi-Fi signal",
                    &signal(wifi),
                    "Local radio",
                    C::from_rgb(151, 83, 196),
                );
                let bottom = h - 222.;
                plot(
                    ui,
                    rect(x, 225., w, bottom - 241.),
                    &rates(),
                    "Traffic   /   Mbps",
                    ["Download", "Upload"],
                    [&window, "Now"],
                    false,
                );
                table(
                    ui,
                    rect(x, bottom, half, 198.),
                    "Connection",
                    &[
                        ("Gateway", gateway),
                        ("Wi-Fi", wifi.ssid.clone()),
                        ("Channel", wifi.channel.clone()),
                        ("Link type", wifi.phy.clone()),
                    ],
                );
                table(
                    ui,
                    rect(x + half + 16., bottom, half, 198.),
                    "Gateway quality",
                    &[
                        ("Median", ms(m.median)),
                        ("95th percentile", ms(m.p95)),
                        ("RTT change", change),
                        (
                            "Replies",
                            if latest.gw.is_some() {
                                format!("{} / {}", history.len() - m.missed, history.len())
                            } else {
                                "—".into()
                            },
                        ),
                    ],
                );
            }
            1 => {
                for (i, k) in ["Latency", "Throughput", "Signal"].iter().enumerate() {
                    if button(
                        ui,
                        rect(x + i as f32 * 135., y, 124., 36.),
                        k,
                        self.metric == i,
                    ) {
                        self.metric = i
                    }
                }
                let (data, name, keys) = match self.metric {
                    0 => (
                        history.iter().map(|v| [v.map(f64::from), None]).collect(),
                        "Latency   /   ms",
                        ["Gateway", ""],
                    ),
                    1 => (rates(), "Traffic   /   Mbps", ["Download", "Upload"]),
                    _ => (
                        st.samples
                            .iter()
                            .map(|s| [s.wifi.strength.map(|n| f64::from(n).abs()), None])
                            .collect(),
                        if wifi.unit == "%" {
                            "Signal   /   %"
                        } else {
                            "Signal   /   −dBm"
                        },
                        ["Wi-Fi", ""],
                    ),
                };
                plot(
                    ui,
                    rect(x, y + 53., w, h - 420.),
                    &data,
                    name,
                    keys,
                    [&window, "Now"],
                    false,
                );
                let top = h - 250.;
                table(
                    ui,
                    rect(x, top, half, 226.),
                    "Gateway statistics",
                    &[
                        ("Median", ms(m.median)),
                        ("Peak", ms(m.peak)),
                        ("95th percentile", ms(m.p95)),
                        ("RTT change", change),
                        ("Spikes", m.spikes.to_string()),
                    ],
                );
                table(
                    ui,
                    rect(x + half + 16., top, half, 226.),
                    "Wireless details",
                    &[
                        ("Signal", signal(wifi)),
                        (
                            "Noise",
                            wifi.noise.map_or("—".into(), |n| format!("{n} dBm")),
                        ),
                        (
                            "Signal / noise",
                            wifi.noise.zip(wifi.strength).map_or("—".into(), |(n, s)| {
                                format!("{} dB", s.saturating_sub(n))
                            }),
                        ),
                        ("Tx rate (Mbps)", wifi.rate.clone()),
                        ("Channel", wifi.channel.clone()),
                    ],
                );
            }
            2 => {
                if !st.testing {
                    if button(ui, rect(x, y, 165., 38.), "Run 30 probes", true) {
                        st.test = Default::default();
                        st.testing = self.tx.send(Command::Test).is_ok();
                        st.message.clear()
                    }
                    if !st.test[0].is_empty()
                        && button(ui, rect(x + 181., y, 130., 38.), "Export CSV", false)
                    {
                        st.message =
                            export(&st.test).unwrap_or_else(|_| "Could not save CSV".into())
                    }
                } else {
                    label(
                        ui,
                        x,
                        y + 19.,
                        format!("Testing    {} / 30", st.test[0].len()),
                        16.,
                        ACC,
                    )
                }
                let n = st.test[0].len();
                right(ui, x + w, y + 19., &st.message, 12., GRAY);
                let rows = st.test.each_ref().map(|v| Metrics::from(v));
                let top = y + 60.;
                card(ui, rect(x, top, w, 194.));
                for (idx, key) in ["Target", "Median", "P95", "Peak", "RTT change", "Replies"]
                    .iter()
                    .enumerate()
                {
                    let col = x + 20. + (w - 36.) * [0., 0.22, 0.37, 0.49, 0.62, 0.85][idx];
                    label(ui, col, top + 24., key, 13., GRAY);
                    for (j, v) in rows.iter().enumerate() {
                        let a = top + 46. + j as f32 * 46.;
                        if idx == 0 {
                            line(ui, pt(x + 20., a), pt(x + w - 20., a), LINE, 1.)
                        }
                        let value = match idx {
                            0 => ["Gateway", "1.1.1.1", "8.8.8.8"][j].into(),
                            1 => ms(v.median),
                            2 => ms(v.p95),
                            3 => ms(v.peak),
                            4 => v.change.map_or("—".into(), |c| format!("{c:.1} ms")),
                            _ => {
                                if n == 0 || j == 0 && latest.gw.is_none() {
                                    "—".into()
                                } else {
                                    format!("{} / {n}", n - v.missed)
                                }
                            }
                        };
                        label(ui, col, a + 23., value, 15., INK)
                    }
                }
                let (a, b) = if n == 0 || st.testing {
                    (
                        "PUBLIC PING TEST",
                        "Sends ICMP probes to both public targets. Each target sees your public IP.",
                    )
                } else {
                    assessment(&rows, n)
                };
                label(ui, x, top + 225., a, 14., ACC);
                label(ui, x, top + 250., b, 14., GRAY);
                let data: Vec<_> = (0..n)
                    .map(|i| [st.test[1][i].map(f64::from), st.test[2][i].map(f64::from)])
                    .collect();
                plot(
                    ui,
                    rect(x, top + 275., w, h - top - 299.),
                    &data,
                    "Internet latency   /   ms",
                    ["1.1.1.1", "8.8.8.8"],
                    ["Start", "Latest"],
                    false,
                );
            }
            3 => {
                for (i, k) in ["24 hours", "7 days", "30 days"].iter().enumerate() {
                    if button(
                        ui,
                        rect(x + i as f32 * 122., y, 112., 36.),
                        k,
                        self.span == i,
                    ) {
                        self.span = i
                    }
                }
                let (step, n) = [(3600, 24), (86400, 7), (86400, 30)][self.span];
                let agg = aggregate(&st.usage, now(), step, n);
                for i in 0..2 {
                    tile(
                        ui,
                        rect(x + i as f32 * (half + 16.), y + 54., half, 109.),
                        ["Downloaded", "Uploaded"][i],
                        &bytes(agg.iter().fold(0u64, |a, v| a.saturating_add(v[i]))),
                        &format!("Session   {}", bytes(st.total[i])),
                        [ACC, BLUE][i],
                    )
                }
                let data: Vec<_> = agg
                    .iter()
                    .map(|v| v.map(|n| Some(n as f64 / 1e6)))
                    .collect();
                plot(
                    ui,
                    rect(x, y + 181., w, h - y - 248.),
                    &data,
                    "Transfer   /   MB",
                    ["Download", "Upload"],
                    if n == 24 {
                        ["Hourly · UTC", "This hour"]
                    } else {
                        ["Daily · UTC", "Today"]
                    },
                    true,
                );
                label(
                    ui,
                    x,
                    h - 37.,
                    "Includes local transfers on monitored interfaces. Empty intervals may have no readings.",
                    13.,
                    GRAY,
                )
            }
            4 => {
                if button(ui, rect(x + w - 120., y, 120., 34.), "Clear events", false) {
                    st.events.clear()
                }
                label(
                    ui,
                    x,
                    y + 17.,
                    format!("Events   /   {}   /   UTC", st.events.len()),
                    15.,
                    GRAY,
                );
                card(ui, rect(x, y + 52., w, h - y - 76.));
                ui.scope_builder(
                    egui::UiBuilder::new().max_rect(rect(x + 16., y + 64., w - 32., h - y - 101.)),
                    |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            if st.events.is_empty() {
                                ui.label("No events yet.");
                            }
                            for (t, msg) in &st.events {
                                ui.horizontal(|ui| {
                                    ui.add_space(8.);
                                    ui.colored_label(GRAY, time(*t));
                                    ui.add_space(24.);
                                    ui.colored_label(INK, msg);
                                });
                                ui.separator();
                            }
                        });
                    },
                );
            }
            _ => {
                card(ui, rect(x, y, w, 146.));
                label(ui, x + 20., y + 29., "Sampling interval", 19., INK);
                label(
                    ui,
                    x + 20.,
                    y + 58.,
                    "Applies to this session. Wi-Fi information refreshes about every 24 seconds.",
                    14.,
                    GRAY,
                );
                for (i, k) in [2, 3, 5, 10].iter().enumerate() {
                    if button(
                        ui,
                        rect(x + 20. + i as f32 * 110., y + 84., 98., 38.),
                        &format!("{k} sec"),
                        self.interval == *k,
                    ) {
                        self.interval = *k;
                        let _ = self.tx.send(Command::Interval(*k));
                    }
                }
                table(
                    ui,
                    rect(x, y + 164., w, 188.),
                    "Local storage",
                    &[
                        ("Usage file", "~/.cellscope/usage.json".into()),
                        ("Retention", "400 days".into()),
                        ("Interfaces", latest.names.clone()),
                        (
                            "History",
                            if self.demo {
                                "Demo only"
                            } else if latest.saved {
                                "Saving locally"
                            } else {
                                "Unavailable"
                            }
                            .into(),
                        ),
                    ],
                );
                label(ui, x, y + 391., "Privacy", 19., INK);
                for (i, v) in [
                    "Monitoring measures this computer and the private gateway.",
                    "Only a manual diagnostics test contacts public ping targets.",
                    "No device discovery, router login or background web server.",
                ]
                .iter()
                .enumerate()
                {
                    label(ui, x, y + 425. + i as f32 * 25., v, 14., GRAY);
                }
            }
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        for update in self.rx.try_iter() {
            match update {
                Update::Sample(s, bytes) => {
                    if let Some(v) = bytes {
                        record(&mut self.state.usage, s.time, v);
                        for j in 0..2 {
                            self.state.total[j] += v[j]
                        }
                    }
                    self.state.push(*s)
                }
                Update::History(h) => self.state.usage = h,
                Update::Probe(values) => {
                    for (dst, v) in self.state.test.iter_mut().zip(values) {
                        dst.push(v)
                    }
                    if self.state.test[0].len() == 30 {
                        self.state.testing = false;
                        self.state.event(now(), "Diagnostics completed".into())
                    }
                }
            }
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG))
            .show(ctx, |ui| self.display(ui));
    }
}
impl Drop for App {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
pub fn launch(demo: bool) -> io::Result<()> {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../packaging/icon.png"))
        .map_err(io::Error::other)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([1120., 740.])
            .with_min_inner_size([944., 660.]),
        ..Default::default()
    };
    eframe::run_native(
        "CellScope",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::light());
            let (tx, rx, worker) = start(cc.egui_ctx.clone(), demo);
            let mut state = State::default();
            if demo {
                demo_samples(&mut state)
            }
            Ok(Box::new(App {
                worker: Some(worker),
                state,
                tx,
                rx,
                page: 0,
                interval: 3,
                demo,
                span: 0,
                metric: 0,
            }))
        }),
    )
    .map_err(|e| io::Error::other(e.to_string()))
}
