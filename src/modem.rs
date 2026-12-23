use std::{
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration as D,
};
pub const KEYS: [&str; 10] = [
    "network_type",
    "cell_id",
    "nr5g_cell_id",
    "wan_active_band",
    "lte_rsrp",
    "lte_rsrq",
    "lte_snr",
    "nr5g_rsrp",
    "nr5g_rsrq",
    "nr5g_snr",
];
pub fn parse(body: &str) -> Option<Vec<String>> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    let v: Vec<_> = KEYS
        .iter()
        .map(|k| {
            let val = &json[*k];
            let s = if val.is_number() {
                val.to_string()
            } else {
                val.as_str().unwrap_or("").trim().to_string()
            };
            if s.len() > 40
                || s.starts_with(['=', '+', '@'])
                || (s.starts_with('-') && !s.as_bytes().get(1).is_some_and(u8::is_ascii_digit))
                || !s
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || " ._-+/".contains(c))
                || ["--", "-", "N/A", "null"].contains(&s.as_str())
            {
                String::new()
            } else {
                s
            }
        })
        .collect();
    v.iter().any(|s| !s.is_empty()).then_some(v)
}
#[derive(Clone, Copy)]
pub enum Driver {
    Zte,
    Huawei,
}
impl Driver {
    fn path(self) -> String {
        match self {
            Self::Zte => format!(
                "/goform/goform_get_cmd_process?isTest=false&cmd={}&multi_data=1",
                KEYS.join(",")
            ),
            Self::Huawei => "/api/device/signal".into(),
        }
    }
    pub fn decode(self, body: &str) -> Option<Vec<String>> {
        match self {
            Self::Zte => parse(body),
            Self::Huawei => {
                #[derive(serde::Deserialize, Default)]
                #[serde(default)]
                struct Signal {
                    cell_id: String,
                    band: String,
                    rsrp: String,
                    rsrq: String,
                    sinr: String,
                    nrrsrp: String,
                    nrrsrq: String,
                    nrsinr: String,
                }
                let d: Signal = quick_xml::de::from_str(body).ok()?;
                parse(&serde_json::json!({"cell_id":d.cell_id,"wan_active_band":d.band,"lte_rsrp":d.rsrp,"lte_rsrq":d.rsrq,"lte_snr":d.sinr,"nr5g_rsrp":d.nrrsrp,"nr5g_rsrq":d.nrrsrq,"nr5g_snr":d.nrsinr}).to_string())
            }
        }
    }
    pub fn read(self, ip: Ipv4Addr) -> Option<Vec<String>> {
        self.decode(&get_status(ip, &self.path())?)
    }
}
pub(crate) fn get_status(ip: Ipv4Addr, path: &str) -> Option<String> {
    if !ip.is_private() {
        return None;
    }
    let d = D::from_millis(600);
    let mut s = TcpStream::connect_timeout(&SocketAddr::from((ip, 80)), d).ok()?;
    s.set_read_timeout(Some(d)).ok()?;
    s.set_write_timeout(Some(d)).ok()?;
    write!(
        s,
        "GET {} HTTP/1.0\r\nHost: {ip}\r\nConnection: close\r\n\r\n",
        path
    )
    .ok()?;
    let end = std::time::Instant::now() + d;
    let mut bytes = Vec::new();
    let mut buf = [0; 4096];
    loop {
        s.set_read_timeout(Some(end.checked_duration_since(std::time::Instant::now())?))
            .ok()?;
        let n = s.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        if bytes.len() + n > 65536 {
            return None;
        }
        bytes.extend_from_slice(&buf[..n]);
    }
    let raw = std::str::from_utf8(&bytes).ok()?;
    let (head, body) = raw.split_once("\r\n\r\n")?;
    if head.split_whitespace().nth(1)? != "200" {
        return None;
    }
    Some(body.to_owned())
}
