# Development notes

## Dependencies

Cargo resolves the pinned ch58x-hal revision.
A Git submodule pins Smart Keymap;
 initialize it with `git submodule update --init`.
The included example keymap requires no other configuration repository.
The build links the WCH BLE archive supplied by the HAL;
 see the HAL vendor notices for license and use restrictions.
The application does not require a separate SDK clock calibration archive.

Set `CARGO_NET_OFFLINE=true` once the Cargo cache and submodules are populated.

For local HAL development, temporarily add a patch to `.cargo/config.toml`:

```toml
[patch."https://github.com/rgoulter/ch32-rs--ch58x-hal.git"]
ch58x-hal = { path = "/absolute/path/to/ch58x-hal" }
```

Run `cargo update -p ch58x-hal` to resolve the local override.
Restore the configuration and lockfile before committing unrelated firmware changes.

Keymap generation uses a timeout of 300 seconds by default;
 set `SMART_KEYMAP_NICKEL_TIMEOUT_SECS` to increase it.

## Link a prebuilt keymap

Use a directory containing `libsmart_keymap.a` built for `riscv32imac-unknown-none-elf`,
 using the Smart Keymap ABI from the pinned submodule and the same key count as the board.
The archive does not expose its key count for validation.

```sh
just build-reference /absolute/path/to/keymap-lib
```

This produces `target/flash/wabble60-reference.bin`.
An optional second argument selects a different board.

## Verify

Run `just check` to format-check the Rust source,
 run host tests and cross-build the WABBLE-60 example and a synthetic alternate board.
The WABBLE-60 example is built with and without the `ble-battery-service` feature,
 leaving the default image under `target/flash/`.
The host tests exercise matrix mapping, debounce, USB control requests,
 reports, transport routing, physical passkey entry, diagnostics and BLE scan response data.

On hardware, pair with a Bluetooth host and confirm ordinary typing,
 reconnect and USB-to-BLE-to-USB handoff.
Use separate USB and BLE hosts to verify the destination of the keyboard reports.

## Transport routing

The hardware-independent transport policy in `src/transport_policy/`
 is exercised by host tests.
The adapter in `src/full_route.rs` supplies the current drivers' readiness and connection epochs;
 the existing BLE driver retains responsibility for pairing, advertising and reconnect.
The policy also models states for controls not yet exposed by the firmware.
