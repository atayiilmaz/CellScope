# CellScope

[Download the latest release](https://github.com/atayiilmaz/CellScope/releases/latest) · [MIT license](LICENSE) · Developed by [Ata Berk Yılmaz](https://github.com/atayiilmaz)

CellScope is a Rust command-line tool for troubleshooting latency on Wi-Fi, Ethernet and mobile hotspots. It compares your local gateway with two public IPv4 targets. No SIM card or cellular modem is required. On compatible devices, it also records when a serving cell ID changes so you can compare those events with latency spikes.

## Local network dashboard

![CellScope demo showing traffic, device list and Wi-Fi activity](docs/dashboard.webp)

Extract the [latest release](https://github.com/atayiilmaz/CellScope/releases/latest) and run one of these commands in its folder. On Windows use `.\cellscope.exe` in PowerShell.

```sh
./cellscope --dashboard --demo
./cellscope --dashboard
./cellscope --dashboard --no-browse
```

The Rust process opens your browser at a random loopback port. Set `CELLSCOPE_NO_OPEN=1` to open the printed URL manually. Stop with Ctrl+C. Demo mode simulates a new tablet, a switch between access points and weak signal recovery without reading or saving real usage.

- **Local discovery** works without a modem account or router API. On your own trusted network, run `--dashboard`. CellScope checks IPv4 and IPv6 neighbor tables about every 10 seconds. On private IPv4 networks it also browses common Bonjour services and SSDP root devices via local multicast about every 30 seconds. Use `--dashboard --no-browse` to disable multicast. The gateway latency check still runs.
- **Devices** excludes the gateway and this computer where identifiable. Entries use MAC addresses when available and fall back to IP addresses when necessary. Addresses can change or be reused. The service label is a hint, not proof of identity. The dashboard does not fetch advertised URLs.
- **Replied** indicates a service response in the last 90 seconds. **Cached** entries may be stale. **Earlier** entries remain in the tab for up to 15 minutes after disappearing. Sleeping devices, network isolation, OS restrictions and multicast filters can hide clients. Counts and notifications reflect observations, not guaranteed connections or disconnections.
- **Name** and **Mark known** are tab-only labels, cleared on reload or a detected network change. They do not control access. Known labels require a MAC address. Use the device view menu to filter recent responses or unmarked devices.
- **Router diagnostics** show the configured address and the HTTP or parsing error when available. On a trusted home network, use `--zte auto` or `--huawei auto` to follow the detected private IPv4 gateway. Stop before switching networks. A VPN or mesh may change that gateway. You can supply the actual router IP instead. CellScope uses read-only HTTP without credentials. Firmware may omit wired clients, return a login page or require HTTPS. Check the list in the router admin panel if access is denied. Client isolation and an empty neighbor cache can hide other devices. ZTE MC8520B support is experimental.
- **Connection and latency** show local IPv4, interface names, session traffic and up to 60 ICMP echo results from the private gateway. Missing replies may reflect ICMP filtering. The dashboard does not ping public targets. Use `--quick` to compare public targets.
- **Radio details** include channel, noise, signal-to-noise ratio and link speed where exposed by the OS. Supported modem modes also request network type, band and LTE/5G measurements. Missing values are shown as dashes. Cell IDs are omitted.
- **Activity** uses the initial list as a baseline. A newly seen MAC address can be a returning device with a randomized address. Choose **Enable alerts** and allow notifications in your browser. Keep the tab open. A new port may require permission again.
- **Wi-Fi** monitors the computer's current SSID, access point and signal where available. Weak signal alerts start at –75 dBm or 35%. Ethernet alone cannot report the router's radio status. OS permissions, localized system tools and missing utilities such as nmcli can limit readings.
- **Charts** switch between traffic and observed device counts. Live shows recent samples. Today and Month use local hours and days. Year uses UTC months. Counts are peaks per interval. Traffic covers this computer's monitored interfaces while the dashboard runs, including LAN transfers. It cannot determine household usage or individual client consumption.
- **Storage** keeps up to 400 days of 15-minute totals and peak counts in `~/.cellscope/usage.json`. Recent changes may take 30 seconds to save. Stop the dashboard and delete this file to reset history. Use one instance at a time. Addresses, device names and alerts stay in memory. Browser notifications may appear on the lock screen.

## Quick start

Download the ZIP for your platform from [Releases](https://github.com/atayiilmaz/CellScope/releases), then extract it to a writable folder. Starting with v0.3.0, the CLI is in English. The binaries are unsigned. You can also build from source.

| Platform | Package | Run |
| --- | --- | --- |
| Windows x64 | `cellscope-windows-x64.zip` | Open `cellscope.exe` |
| Linux x64 | `cellscope-linux-x64.zip` | Run `./cellscope` in a terminal |
| macOS Apple silicon | `cellscope-macos-arm64.zip` | Run `./cellscope` in Terminal |
| macOS Intel | `cellscope-macos-x64.zip` | Run `./cellscope` in Terminal |

On macOS and Linux, run `chmod +x cellscope` if the executable bit is missing. Linux needs a working `ping` command and uses `ip` for gateway detection. On Debian and Ubuntu, the packages are `iputils-ping` and `iproute2`. Windows uses PowerShell for gateway detection.

### Try it without a cellular modem

Open a terminal in the extracted folder. On Windows, replace `./cellscope` with `.\cellscope.exe` in PowerShell.

```sh
./cellscope --demo
./cellscope --quick
./cellscope --live
```

- **Offline demo** shows 12 simulated samples with a latency spike and a missing reply. It makes no network requests and writes no files.
- **Quick check** takes 30 live samples on the current network and writes a CSV. It skips the router if no private IPv4 gateway is detected. It never queries the router's signal API.
- **Live dashboard** shows 60 samples in place, with current RTT and a 24-sample history per target. Use a terminal at least 72 columns wide. Windows Terminal, macOS Terminal and ANSI terminals on Linux support this view. Redirected output and basic consoles use a scrolling table. Set `NO_COLOR=1` to disable color.
- **Interactive mode** starts with `./cellscope` and offers the following prompts. Use `--help` for a short summary or `--version` to check the build.

1. **Router address** — Press Enter to accept the suggested gateway. A VPN, mesh network or second router can change the default gateway. Enter the router's private IPv4 address if needed, or type `-` to skip the local target.
2. **Sample count** — Try 300 samples at idle and 600 while gaming. If you move the router, wait for the connection to settle before repeating the test.
3. **Optional cellular readings** — With a router address selected, press Enter for ping only, type `1` for ZTE or `2` for Huawei HiLink. Only query a router you are authorized to use.
4. **Results** — Let the test finish to see the summary. Each run saves a new `cellscope-*.csv` in the working directory. Ctrl+C stops the test without printing the summary.

## Router compatibility

| Mode | Requirements | Support |
| --- | --- | --- |
| Ping only | ICMP replies from one or more targets | Works across carriers and brands. External measurements can continue if the router ignores ping. |
| ZTE | A goform status endpoint returning JSON | Experimental. Physical devices, including the Turkcell MC8520B, still need testing. |
| Huawei HiLink | An XML response from `/api/device/signal` | Experimental. Tested with sample data. |

CellScope attempts a read-only HTTP request every five samples when a modem driver is selected. If the first response has no recognized fields, the rest of the run uses ping only. Firmware requiring login, HTTPS, redirects or a dedicated session is unsupported. There is no direct USB, serial, MBIM or QMI driver.

CellScope leaves router settings and routing unchanged. It does not lock bands or cells or set up a VPN.

## Reading the results

Each completed test prints a network report. The CSV format is unchanged. Live charts update only when a new sample arrives. Higher blocks mean longer round trips. A cross marks a missing reply. Peak and missed values on the live screen cover the last 24 samples, while the report covers the full run.

### Diagnostic rules

The report describes the two public ICMP targets. It reports missing or limited data before drawing conclusions. With at least 10 samples and 5 replies per target, missed replies, a spike of 30 ms or more above the target median, or a mean RTT change of at least 10 ms trigger a **VARIABLE** result. Otherwise, two medians of 100 ms or more trigger **HIGH LATENCY**. Other complete runs are labeled **STABLE**.

If both targets spike in the same sample, CellScope checks whether router RTT rose at least 10 ms above its own median. Samples without a router reply are excluded from this comparison. A router p95 of 10 ms or more can prompt a local comparison. These thresholds are troubleshooting heuristics, not proof of a particular cause.

### Columns

- **Latency** — Samples start roughly once a second. `unix_s` is the Unix timestamp at the start of the sample. The `modem_ms` column stores the local gateway latency for all router types. An empty latency field means the target was skipped or no valid reply arrived. A zero can represent a sub-millisecond response. Timeouts are 850 ms on Windows and about one second on macOS and Linux.
- **Summary** — The median describes a typical reply. The 95th percentile (p95) is the time at or below which 95% of successful replies arrived. The consecutive difference is the mean absolute difference between adjacent successful round trips.
- **Troubleshooting** — If both public targets spike while the router stays stable, investigate the mobile link and upstream network. If all three spike, check the local connection and router load. ICMP results alone cannot establish game-server latency or in-game packet loss.
- **Cell changes** — `radio_sample=1` marks a read attempt. `cell_change=1` means at least one reported cell ID changed since its last valid reading. Zero means no change was observed. Missing data can hide changes, and multiple cells can share a base station.
- **Signal** — Values retain the router's formatting. The HiLink driver maps `rsrp`, `rsrq` and `sinr` to the LTE columns. Check the meaning against your firmware and network mode.

## Privacy

CLI ping measurements are stored in local CSV files. The demo never contacts the targets listed on screen. CellScope compares raw cell IDs in memory and leaves the two ID columns empty for compatibility. Public ping targets `1.1.1.1` and `8.8.8.8` see your source IP address. No modem password is needed. Remove identifiers, session data and full modem responses before reporting an issue.

## Build from source

Install Rust 1.88 or later and the build tools for your platform.

```sh
git clone https://github.com/atayiilmaz/CellScope.git
cd CellScope
cargo test --locked
cargo run --release --locked
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for guidance on adding modem drivers. GitHub Actions tests and builds the project on Windows, Linux and macOS.

## License

[MIT](LICENSE) © 2026 Ata Berk Yılmaz
