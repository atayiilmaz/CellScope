# Contributing to CellScope

## Reproduce a connection issue

Include the operating system, CellScope version, connection type and a short description of what you expected and observed. For cellular issues, include the router model and firmware version if known. Remove addresses, cell IDs, IMEI, IMSI, SIM numbers, credentials and session data. Do not post complete modem responses.

## Add a router driver

1. Add a variant to `Driver` in `src/modem.rs`. Use a read-only status endpoint and map the response to the fields in `KEYS`. Leave unavailable values blank.
2. Keep raw cell IDs out of terminal output and CSV files. Use synthetic fixtures for valid responses, missing values, login pages and errors.
3. Update the interactive menu and the README compatibility table. Mark support as experimental until verified on hardware.

## Test changes

Use English for CLI text. Run the following checks before opening a pull request.

```sh
cargo fmt --check
cargo test --locked
cargo run --locked -- --demo
```

For a live check on your current network, run `cargo run --locked -- --quick`. Keep generated CSV files out of commits.
