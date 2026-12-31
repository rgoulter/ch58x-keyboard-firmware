let C = import "board-contract.ncl" in
let distinct = fun values =>
  values |> std.array.all (fun x =>
    std.array.length (std.array.filter (fun y => x == y) values) == 1) in
let key_to_rust = match {
  'NoKey => "None",
  'Key index => "Some(%{std.to_string index})",
} in
let optional_index_to_rust = fun index => if index == null then "None" else "Some(%{std.to_string index})" in
let rust_array = fun xs => "[%{std.string.join ", " xs}]" in
C.Board & {
  cols,
  rows,
  key_indices,
  keymap_index_for_key,
  passkey,
  # Normalize legacy explicit tables at the boundary.
  matrix_indices =
    if key_indices != null && keymap_index_for_key == null then
      key_indices |> std.array.map (std.array.map (fun index =>
        if index == null then 'NoKey else 'Key index))
    else if key_indices == null && keymap_index_for_key != null then
      std.array.generate (fun col =>
        std.array.generate (fun row =>
          keymap_index_for_key { column_index = col, row_index = row })
          (std.array.length rows))
        (std.array.length cols)
    else std.fail_with "Define exactly one of key_indices or keymap_index_for_key",

  indices = matrix_indices
    |> std.array.flatten
    |> std.array.filter_map (match {
      'NoKey => 'None,
      'Key index => 'Some index,
    }),
  key_count = std.array.length indices,
  passkey_indices =
    passkey.digits @ [passkey.enter, passkey.backspace, passkey.escape]
    |> std.array.filter (fun x => x != null),

  valid =
    std.array.length cols > 0 && std.array.length rows > 0 &&
    distinct (cols @ rows) &&
    std.array.length matrix_indices == std.array.length cols &&
    std.array.all (fun xs => std.array.length xs == std.array.length rows) matrix_indices &&
    distinct indices && std.array.all (fun i => i < key_count) indices &&
    std.array.length passkey.digits == 10 &&
    distinct passkey_indices && std.array.all (fun i => i < key_count) passkey_indices,

  board_rs =
    if !valid then std.fail_with "Invalid matrix or passkey indices"
    else m%"
      pub const KEYS: usize = %{std.to_string key_count};
      pub const COLS: usize = %{std.to_string (std.array.length cols)};
      pub const ROWS: usize = %{std.to_string (std.array.length rows)};
      pub const KEY_INDICES: [[Option<usize>; ROWS]; COLS] = %{
        matrix_indices |> std.array.map (fun xs => rust_array (std.array.map key_to_rust xs)) |> rust_array
      };
      pub const DIGITS: [u16; 10] = %{passkey.digits |> std.array.map std.to_string |> rust_array};
      pub const ENTER: u16 = %{std.to_string passkey.enter};
      pub const BACKSPACE: Option<u16> = %{optional_index_to_rust passkey.backspace};
      pub const ESCAPE: Option<u16> = %{optional_index_to_rust passkey.escape};
      #[allow(unused_macros)]
      macro_rules! matrix_pins {
          ($p:ident) => {{
              let cols = %{
                cols |> std.array.map (fun pin => "Output::new($p.%{pin}, Level::Low, OutputDrive::_5mA).degrade()") |> rust_array
              };
              let rows = %{
                rows |> std.array.map (fun pin => "Input::new($p.%{pin}, Pull::Down).degrade()") |> rust_array
              };
              (cols, rows)
          }};
      }
      "%,
}
