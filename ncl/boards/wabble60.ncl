let C = import "board-contract.ncl" in

# WABBLE-60: a physical 5-row, 12-column matrix, numbered row-wise.
let physical_rows = 5 in
let physical_cols = 12 in
let physical_index = fun row col => row * physical_cols + col in

{
  cols = ["PA4", "PA5", "PA15", "PA14", "PA13", "PA12", "PA11", "PA10"],
  rows = ["PA8", "PA9", "PB15", "PB14", "PB13", "PB12", "PB7", "PB4"],

  # The electrical matrix is 8x8 and wires the physical switches column-wise.
  # The four remaining electrical positions have no switch.
  keymap_index_for_key = fun { column_index, row_index } =>
    let columnwise_index = column_index * std.array.length rows + row_index in
    if columnwise_index >= physical_rows * physical_cols then 'NoKey
    else
      let physical_col = std.number.floor (columnwise_index / physical_rows) in
      let physical_row = columnwise_index % physical_rows in
      'Key (physical_index physical_row physical_col),

  # Physical, zero-based row/column positions, independent of keymap layers.
  passkey = {
    # Digit 0 is the eleventh key, digits 1 through 9 are the second to tenth.
    digits = [physical_index 0 10] @
      std.array.generate (fun i => physical_index 0 (i + 1)) 9,
    enter = physical_index 4 7,
    backspace = physical_index 1 11,
    escape = physical_index 2 0,
  },
} | C.Board
