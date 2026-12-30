let Pin = std.contract.from_predicate (fun x =>
  std.is_string x && std.string.is_match "^(PA([0-9]|1[0-5])|PB([0-9]|1[0-9]|2[0-3]))$" x) in
let Index = std.contract.from_predicate (fun x =>
  std.is_number x && x >= 0 && x <= 65535 && x % 1 == 0) in
let OptionalIndex = std.contract.from_predicate (fun x =>
  x == null || (std.is_number x && x >= 0 && x <= 65535 && x % 1 == 0)) in
let distinct = fun values =>
  values |> std.array.all (fun x =>
    std.array.length (std.array.filter (fun y => x == y) values) == 1) in
let some = fun index => if index == null then "None" else "Some(%{std.to_string index})" in
let rust_array = fun xs => "[%{std.string.join ", " xs}]" in
{
  cols | Array Pin,
  rows | Array Pin,
  key_indices | Array (Array OptionalIndex),
  passkey | {
    digits | Array Index,
    enter | Index,
    backspace | OptionalIndex | default = null,
    escape | OptionalIndex | default = null,
  },

  indices = key_indices |> std.array.flatten |> std.array.filter (fun x => x != null),
  key_count = std.array.length indices,
  passkey_indices =
    passkey.digits @ [passkey.enter, passkey.backspace, passkey.escape]
    |> std.array.filter (fun x => x != null),

  valid =
    std.array.length cols > 0 && std.array.length rows > 0 &&
    distinct (cols @ rows) &&
    std.array.length key_indices == std.array.length cols &&
    std.array.all (fun xs => std.array.length xs == std.array.length rows) key_indices &&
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
        key_indices |> std.array.map (fun xs => rust_array (std.array.map some xs)) |> rust_array
      };
      pub const DIGITS: [u16; 10] = %{passkey.digits |> std.array.map std.to_string |> rust_array};
      pub const ENTER: u16 = %{std.to_string passkey.enter};
      pub const BACKSPACE: Option<u16> = %{some passkey.backspace};
      pub const ESCAPE: Option<u16> = %{some passkey.escape};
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
