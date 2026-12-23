# CellScope

[Download the latest release](https://github.com/atayiilmaz/CellScope/releases/latest) · [MIT license](LICENSE) · Developed by [Ata Berk Yılmaz](https://github.com/atayiilmaz)

CellScope is a native Rust desktop app for measuring latency, Wi-Fi quality and traffic on your computer. It runs without a browser, web server or modem login. Device discovery is disabled in this release.

![CellScope desktop in offline demo mode](docs/desktop.webp)

## Install

| Platform | Package | Launch |
| --- | --- | --- |
| macOS 12+ (Apple silicon and Intel) | `cellscope-macos-universal.dmg` | Open the image, drag CellScope into Applications, then open CellScope. |
| Windows x64 | `cellscope-windows-x64.zip` | Extract and open `CellScope.exe`. Use `cellscope-cli.exe` for terminal commands. |
| Linux x64 | `cellscope-linux-x64.zip` | Extract and run `./CellScope`. Use `chmod +x CellScope` if needed. |

The Mac app has an ad-hoc signature and is not notarized by Apple. Windows binaries are unsigned. OS security prompts may appear. Check the published SHA-256 hashes. You can also build from source. Linux requires a graphical desktop, OpenGL, `ip` and `ping`. On Debian or Ubuntu the network utilities are in `iproute2` and `iputils-ping`. Some Wi-Fi fields require NetworkManager or OS permissions.

## Desktop guide

- **Overview** displays the current transfer rates, gateway latency, signal and connection details.
- **Measurements** graphs the last 120 samples of gateway latency, traffic and Wi-Fi strength. Gaps indicate missing readings. On the −dBm magnitude chart smaller numbers mean stronger signals.
- **Diagnostics** runs 30 rounds of ICMP probes to the gateway, 1.1.1.1 and 8.8.8.8 on demand. Choose Export CSV after a test to save results in `~/.cellscope`. A missed reply alone cannot establish in-game packet loss.
- **Usage** shows the current and previous UTC time buckets for 24 hours, 7 days or 30 days. Local interface counters include LAN traffic and only cover this computer while the app runs. Older CellScope usage files remain readable. Up to 400 days of totals are stored in `~/.cellscope/usage.json`. Run one instance at a time.
- **Events** shows recent gateway changes, delays, missing replies and Wi-Fi transitions in UTC. The session log stays in memory.
- **Settings** adjusts the sampling interval for the current session. Diagnostics temporarily increases sampling frequency.

## Terminal commands

Start without arguments for the desktop app. The old `--dashboard` flag also opens the native window. The browser interface and discovery options have been removed. Use `--desktop --demo` for an offline desktop preview. On macOS use `/Applications/CellScope.app/Contents/MacOS/CellScope` as the executable. On Linux use `./CellScope` and on Windows use `.\cellscope-cli.exe`.

```sh
./cellscope --demo
./cellscope --quick
./cellscope --live
```

- **Offline demo** shows 12 simulated samples with a latency spike and a missing reply. It makes no network requests and writes no files.
- **Quick check** takes 30 live samples on the current network and writes a CSV. It skips the router if no private IPv4 gateway is detected. It never queries the router's signal API.
- **Live dashboard** shows 60 samples in place, with current RTT and a 24-sample history per target. Use a terminal at least 72 columns wide. Windows Terminal, macOS Terminal and ANSI terminals on Linux support this view. Redirected output and basic consoles use a scrolling table. Set `NO_COLOR=1` to disable color.
- **Interactive mode** starts with `./cellscope --cli` and offers the following prompts. Use `--help` for a short summary or `--version` to check the build.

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

Install Rust 1.90 or later and the build tools for your platform.

```sh
git clone https://github.com/atayiilmaz/CellScope.git
cd CellScope
cargo test --locked
cargo run --release --locked
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for guidance on adding modem drivers. GitHub Actions tests and builds the project on Windows, Linux and macOS.

## License

[MIT](LICENSE) © 2026 Ata Berk Yılmaz
