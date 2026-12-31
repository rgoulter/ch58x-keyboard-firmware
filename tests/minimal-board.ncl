let C = import "board-contract.ncl" in

{
  cols = ["PA4", "PA5", "PA10"],
  rows = ["PA8", "PA9", "PB4", "PB7"],
  keymap_index_for_key = fun { column_index, row_index } =>
    let key = column_index * 4 + row_index in
    if key < 11 then 'Key key else 'NoKey,
  passkey = {
    digits = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
    enter = 10,
  },
} | C.Board
