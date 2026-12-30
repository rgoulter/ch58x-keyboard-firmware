# CH58x keyboard firmware

Dual-mode USB and BLE firmware for WABBLE-60 (CH582F).
It uses Smart Keymap for key behavior, a local pinned CH58x HAL,
and WCH's V2.10 BLE stack.
This repository contains the firmware application, not a copy of the HAL or SDK.

## Build

Initialize the submodules and enter the development environment with [devenv](https://devenv.sh/).

```sh
git submodule update --init
devenv shell
just build
```

The build defaults to the WABBLE-60 (CH582F) and the `ortho-5x12` keymap
 from [smart-keyboard-config](https://github.com/rgoulter/smart-keyboard-config).
Use `just build KEYMAP_FILE` to select a different keymap.
Use `just build KEYMAP_FILE BOARD_FILE` for a different board;
 see [board configuration](docs/board-configuration.md).
The build produces an ELF, binary and SHA-256 checksum under `target/flash/`.

Run `just check` to format-check, test and cross-build the firmware.
For offline builds, local HAL development and prebuilt keymap libraries,
 see the [development notes](docs/development.md).

## Operation

USB has priority when it can send keyboard reports.
Unplug USB to use a paired Bluetooth host.

When the Bluetooth host displays a passkey,
 enter its six digits on the physical number row, including leading zeroes.
Backspace edits the entry, Escape cancels, and Enter submits it.
The passkey expires after 20 seconds;
 these keys are not included in ordinary keyboard reports during entry.

The [USB diagnostic interface](docs/usb-diagnostics.md) reports BLE connection and pairing status.

## Flash

Enter the board's ROM bootloader and flash the binary using [wchisp](https://github.com/ch32-rs/wchisp).

```sh
wchisp flash target/flash/wabble60.bin
```

Verify the firmware is for the connected board.
Do not erase data flash for an ordinary firmware update,
 as that can remove pairing state.

## Limitations

The firmware sends keyboard reports over USB and BLE.
The BLE HID service advertises mouse and consumer control reports,
 but the firmware does not send them or custom Smart Keymap reports.
The BLE Battery Service reports a fixed 100% rather than measuring the battery charge.
The firmware uses a single Bluetooth profile and does not implement explicit host selection.
The USB driver does not distinguish a suspended host from a disconnected cable.

### Bluetooth security

The firmware requests MITM protection and stores bonds using the WCH stack.
Bluetooth keyboard notifications require an encrypted link and a keyboard-report subscription,
 but authenticated pairing and MITM protection have not been verified.
There is no user-controlled pairing window,
 and a pairing request can temporarily intercept ordinary key input even when USB is connected.
Use the firmware with trusted hosts until these security considerations are addressed.

## License

Original application code is licensed under either [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE) at your option.
Adapted WCH SDK code and the vendor libraries supplied by the HAL retain their original notices and terms;
 see [third-party notices](THIRD_PARTY_NOTICES.md).
