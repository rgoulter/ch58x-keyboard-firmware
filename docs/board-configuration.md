# Board configuration

The firmware scans a column-to-row diode matrix on CH58x.
Columns drive high during scan; rows are inputs with pull-downs.
The Nickel configuration specifies GPIO pins, key indices and physical passkey keys.
See [WABBLE-60](../ncl/boards/wabble60.ncl) for a complete board.

To build a board and keymap outside the checkout:

```sh
just build /path/to/keymap.ncl /path/to/board.ncl
```

The board filename determines the image name under `target/flash/`.
Builds share generated board, keymap and Cargo output directories.
Do not run concurrent builds in the same checkout.
Alternatively, specify the board with `CH58X_BOARD` and the keymap with
 `SMART_KEYMAP_CUSTOM_KEYMAP`.

The board definition has these fields:

- `cols`, `rows`: arrays of HAL GPIO names (e.g. `"PA4"`).
  Use distinct pins supported by the device (PA0–PA15 or PB0–PB23).
- `key_indices`: one array per column, with one entry per row.
  Each entry is the zero-based Smart Keymap index, or `null` for an unpopulated position.
  The populated indices must cover the keymap exactly, without duplicates.
- `passkey.digits`: ten distinct physical indices, ordered from digit 0 through 9.
- `passkey.enter`: physical index for submitting the passkey.
- `passkey.backspace`, `passkey.escape`: optional physical indices for editing and cancelling;
  omit them or specify `null` if unavailable.

All passkey indices must be distinct and present in the matrix.
Passkey entry ignores keymap layers.
The matrix and keymap must have the same key count.
Other electrical conventions and transport behavior are not board-configurable.

The alternate board under `tests/` is a synthetic build fixture, not tested hardware.
