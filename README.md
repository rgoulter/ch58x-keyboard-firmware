# CH58x keyboard firmware

Keyboard firmware for the CH58x MCU, supporting dual mode connectivity (BLE, USB).

It uses [Smart Keymap](https://github.com/rgoulter/smart-keymap) for key behavior.

## Features

- USB HID keyboard and Bluetooth Low Energy (HID over GATT) keyboard.
- Automatic transport selection, with USB taking priority when it can send reports.
- Bluetooth passkey entry using the keyboard, and persistent bonding across resets.
- A [USB diagnostic interface](docs/usb-diagnostics.md) for connection and pairing status.
- Custom board definitions and Nickel keymaps.

## Keyboards

[WABBLE-60](https://github.com/rgoulter/keyboard-labs#wabble-60-5x12-ortholinear-ble-risc-v-powered-adaptation-of-peejs-lumberjack-pcb),
 a 5 × 12 ortholinear keyboard using the CH582F.

<img src="https://raw.githubusercontent.com/rgoulter/keyboard-labs/master/docs/images/keyboards/wabble-60/wabble-60.JPG" alt="WABBLE-60" width="600" />

## Build

Initialize the Smart Keymap submodule and enter the development environment with [devenv](https://devenv.sh/).

```sh
git submodule update --init
devenv shell
just build
```

The example board is the WABBLE-60 (CH582F), with the simple QWERTY
 [`ortho-5x12-qwerty` keymap](ncl/keymaps/ortho-5x12-qwerty.ncl) included here.
Hold the fourth key of the bottom row to access the function layer.
[Smart Keyboard Config](https://github.com/rgoulter/smart-keyboard-config) is an example
 of a separate repository containing custom keymaps.
For your own board and keymap, pass the Nickel files directly:

```sh
just build /path/to/my-keymap.ncl /path/to/my-board.ncl
```

See [board configuration](docs/board-configuration.md) for the matrix and physical passkey mapping.
Use `just build KEYMAP_FILE` to change the keymap for the example board.
The build produces an ELF, binary and SHA-256 checksum under `target/flash/`.

The BLE Battery Service is disabled by default.
To enable the placeholder Battery Service, build with the `ble-battery-service` Cargo feature:

```sh
just build ncl/keymaps/ortho-5x12-qwerty.ncl ncl/boards/wabble60.ncl ble-battery-service
```

Run `just check` to format-check, test and cross-build the firmware.
For offline builds, local HAL development and prebuilt keymap libraries,
 see the [development notes](docs/development.md).

## Operation

USB has priority when it can send keyboard reports.
Unplug USB to use a paired Bluetooth host.

When the Bluetooth host displays a passkey,
 enter its six digits, including leading zeroes, using the configured physical keys.
On WABBLE-60 these are the number row, Backspace to edit, Escape to cancel and Enter to submit.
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

- Only keyboard reports are sent over USB and BLE.
  The BLE HID service advertises mouse and consumer control reports,
   but the firmware does not send them or custom Smart Keymap reports.
- Battery charge measurement is not implemented.
  The optional BLE Battery Service reports a fixed 100% when enabled.
- A single Bluetooth profile is supported, without explicit host selection.
- The USB driver does not distinguish a suspended host from a disconnected cable.

### Bluetooth security

- The firmware requests MITM protection and stores bonds using the WCH stack.
  Bluetooth keyboard notifications require an encrypted link and a keyboard-report subscription,
   but authenticated pairing and MITM protection have not been verified.
- There is no user-controlled pairing window.
  A pairing request can temporarily intercept ordinary key input even when USB is connected.

Use the firmware with trusted hosts until these security considerations are addressed.

## License

Original application code is licensed under either [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE) at your option.
Adapted WCH SDK code and the vendor libraries supplied by the HAL retain their original notices and terms;
 see [third-party notices](THIRD_PARTY_NOTICES.md).
