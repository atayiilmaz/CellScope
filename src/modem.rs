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
        self.decode(&get_status(ip, &self.path()).ok()?)
    }
}
pub(crate) fn get_status(ip: Ipv4Addr, path: &str) -> std::io::Result<String> {
    use std::io::Error;
    if !ip.is_private() {
        return Err(Error::other("Expected a private IPv4 address"));
    }
    let d = D::from_millis(1400);
    let mut s = TcpStream::connect_timeout(&SocketAddr::from((ip, 80)), d)?;
    s.set_write_timeout(Some(d))?;
    write!(
        s,
        "GET {path} HTTP/1.0\r\nHost: {ip}\r\nReferer: http://{ip}/\r\nConnection: close\r\n\r\n"
    )?;
    let end = std::time::Instant::now() + d;
    let mut bytes = Vec::new();
    let mut buf = [0; 4096];
    loop {
        s.set_read_timeout(Some(
            end.checked_duration_since(std::time::Instant::now())
                .ok_or_else(|| Error::other("Router read timed out"))?,
        ))?;
        let n = s.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if bytes.len() + n > 262144 {
            return Err(Error::other("Router response exceeded 256 KiB"));
        }
        bytes.extend_from_slice(&buf[..n]);
    }
    response(&bytes)
}
fn response(bytes: &[u8]) -> std::io::Result<String> {
    use std::io::Error;
    let raw =
        std::str::from_utf8(bytes).map_err(|_| Error::other("Unsupported response encoding"))?;
    let (head, body) = raw
        .split_once("\r\n\r\n")
        .ok_or_else(|| Error::other("Incomplete HTTP response"))?;
    let code = head
        .split_whitespace()
        .nth(1)
        .and_then(|x| x.parse::<u16>().ok())
        .unwrap_or_default();
    let reason = match code {
        200 => "",
        401 | 403 => "Access denied. Check the client list in the router admin page.",
        300..=399 => "Redirect. This firmware may require HTTPS or a login.",
        404 => "Client API not found. Check the model and router address.",
        _ => "Unexpected router response.",
    };
    if code != 200 {
        return Err(Error::other(format!("HTTP {code} · {reason}")));
    }
    if head.lines().any(|h| {
        h.split_once(':').is_some_and(|(k, v)| {
            k.eq_ignore_ascii_case("transfer-encoding") && v.trim().eq_ignore_ascii_case("chunked")
        })
    }) {
        let mut rest = body;
        let mut decoded = String::new();
        let bad = || Error::other("Invalid HTTP chunk");
        loop {
            let (len, tail) = rest.split_once("\r\n").ok_or_else(bad)?;
            let n = usize::from_str_radix(len.split(';').next().unwrap().trim(), 16)
                .map_err(|_| bad())?;
            if n == 0 {
                return Ok(decoded);
            }
            decoded.push_str(tail.get(..n).ok_or_else(bad)?);
            rest = tail[n..].strip_prefix("\r\n").ok_or_else(bad)?;
        }
    }
    Ok(body.into())
}
#[test]
fn router_responses() {
    assert!(
        response(b"HTTP/1.1 403 Forbidden\r\n\r\n")
            .unwrap_err()
            .to_string()
            .contains("Access denied")
    );
    assert_eq!(
        response(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n{}\r\n0\r\n\r\n")
            .unwrap(),
        "{}"
    );
}
