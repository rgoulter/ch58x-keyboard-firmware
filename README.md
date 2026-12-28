# CH58x keyboard firmware

Dual-mode USB and BLE firmware for WABBLE-60 (CH582F).
It uses Smart Keymap for key behavior, a local pinned CH58x HAL,
and WCH's V2.10 BLE stack.
This repository contains the firmware application, not a copy of the HAL or SDK.

## Build and test

Install the Rust toolchain specified in `rust-toolchain.toml`
(including its target and LLVM tools), just, Python 3, Git and Nickel 1.16.0.

Prepare the HAL from a checkout containing revision
`b1a5d4d476877a4bb2321aaded5d0c3f857b0561`.
Generate the Smart Keymap static library from revision
`cb2f834b5494dce978b28b0d17ba7382347022da` of Smart Keymap.
Both source checkouts must be clean at their pinned revisions.

Prepare the local input files once, using authorized source checkouts
and an archive matching the SHA-256 in the next section.
The source locations are not part of the firmware configuration:

```sh
just prepare-hal /path/to/ch58x-hal
just prepare-calibration /path/to/libch58x_clock_calibration.a
just keymap /path/to/smart-keymap /path/to/keymap.ncl
just build --offline
just test
```

The build uses `deps/ch58x-hal`, `inputs/libch58x_clock_calibration.a`
and `target/keymap-lib/libsmart_keymap.a` within the checkout.
These prepared inputs are ignored by Git.
To supply a different generated keymap archive directory,
set `SMART_KEYMAP_LIB_DIR`; the calibrated SDK input can be supplied
via `CH58X_CLOCK_CALIBRATION_ARCHIVE` instead of installing it locally.
The calibration hash is checked on each build.

Omit `--offline` when Cargo's cache has not been populated.
The output is `target/flash/wabble60.bin`, with the ELF alongside it.
Building and testing do not flash a device.

The board pin mapping is in `src/board.rs`, the matrix configuration
and debounce in `src/wabble.rs`.
The baseline uses the WABBLE-60 board configuration from
`smart-keyboard-config/keyboards/wabble-60.ncl` and the ortho 5x12 keymap.
The raw keymap archive can also be supplied using `SMART_KEYMAP_LIB_DIR`.

## External binary inputs

The source and binary dependencies are pinned separately from the application:

| Input | SHA-256 |
| --- | --- |
| WCH V2.10 BLE archive in the pinned HAL | `c9831ca3f2ae8c900f17b8065c6285a03016d371580874aa039ce7f38edac816` |
| SDK clock calibration archive | `d71566c6965ebed5f4831500ff60efabfc572b6d309a8148234522f78dcb7a79` |
| Reference Smart Keymap static archive | `6be6438d971ed966820453d76c299ab96a355ad6c50d687dce574a9999be011b` |
| Reference Nickel board config | `0e7eaa3fdd423ecdfc03faf3e885b6cc866d4edb0c076b741c9d12d649c4d684` |
| Reference Nickel keymap | `ae39d80d32ed009aabc3e3e978ff5bcee3728b4e6b89c2f4d0b1688960fb53dd` |

The calibration archive contains the WCH SDK's `CH58x_clk.c.obj`
and `CH58x_sys.c.obj` from the C HID keyboard control,
compiled with `-DCLK_OSC32K=2`.
Use an authorized copy of the SDK archive.
The build refuses other calibration archives because the calibration is part of
the tested runtime. The SDK and BLE archive retain their respective WCH terms;
the application license does not grant additional rights to redistribute them.
Neither binary input is committed here.

## Operation

USB takes priority when connected; unplugging USB permits BLE keyboard reports
over an encrypted, subscribed link.
To pair when the host displays a passkey, enter its six digits on the physical
number row, including leading zeroes. Backspace edits the entry, Escape cancels,
and Enter submits it.
The passkey has a 20-second timeout; passkey input is suppressed from ordinary
keyboard reports.

The firmware advertises preferred BLE connection parameters (10 ms interval,
zero peripheral latency and 5 s supervision timeout).
If needed, it requests the parameters after the encrypted connection settles,
rather than interrupting pairing with an immediate connection update.

On Linux, `just status` reads the vendor USB HID feature report.
It needs read access to the matching hidraw device; it does not send keys or
display passkeys.

## Transport policy

`src/transport_policy/` contains the hardware-independent policy for choosing
and handing off report destinations. The live WABBLE-60 adapter
(`src/full_route.rs`) supplies the existing driver's readiness and epoch
observations and uses only report routing and USB cancellation actions.

The adapter retains the tested USB-first fallback to BLE when USB cannot send.
The driver does not distinguish a suspended host from an unplugged cable;
holding USB through suspend requires a reliable board-specific observation.
The policy models pinned outputs, BLE profiles, pairing windows and a dongle,
but the firmware does not implement these controls yet. Existing physical
passkey entry, BLE connection handling and advertising remain unchanged.
The policy's host tests exercise these modeled states separately from the
hardware integration.

## Flashing

To flash manually on a machine with WABBLE-60 connected in ISP mode,
from the firmware repository:

```fish
set image (realpath target/flash/wabble60.bin)
direnv exec "$HOME/github/rgoulter/smart-keyboard-config" just wch-flash "$image"
```

Verify the correct board and image before running this command.
Do not erase the board just to update firmware; erasing data flash can remove
pairing state.

## Baseline and CI

The starting application is extracted from the hardware-tested
`1c300ff7c3069f5d170a430a37133cb5537cc196` checkpoint of
`ch58x-hal--dual-wabble60-passkey-status`.
It preserves physical passkey entry, USB diagnostics and the delayed connection
parameter request. The earlier `98b6228` discovery failure is not the baseline.

On the M4 development machine, the regenerated keymap archive matched the
reference byte for byte, and the standalone app produced exactly the same
193,976-byte firmware image as the hardware-tested checkpoint:

```
ba0e3e06e08537a6a432cc6aa98ca639d9482a3d7883ca67d8670344841e2b25
```

No new hardware test was performed during extraction.
The application now builds only the tested WABBLE-60 configuration.
The HAL still uses its internal-clock feature; the application's former
bench-stage feature switches are removed.
The transport-policy integration passed a USB/BLE typing smoke test on
WABBLE-60 using the updated desktop keymap.
Removing the application feature switches produced a byte-identical image
to that smoke-tested candidate. This is not full hardware qualification.

`just test` exercises the native Rust modules and Python status decoder.
The checked-in GitHub Actions workflow runs this command only; it does not
cross-build. The cross-build can be added to CI when runners have authorized
access to the pinned HAL and calibration archive and the pinned Smart Keymap
source and Nickel keymap. Use the same `just prepare-hal`, `just keymap`,
and `just build` commands rather than substituting a dummy keymap or BLE stack.
