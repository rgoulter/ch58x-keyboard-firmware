{
  Pin = std.contract.from_predicate (fun x =>
    std.is_string x && std.string.is_match "^(PA([0-9]|1[0-5])|PB([0-9]|1[0-9]|2[0-3]))$" x),

  Index = std.contract.from_predicate (fun x =>
    std.is_number x && x >= 0 && x <= 65535 && x % 1 == 0),

  Nullable = fun contract =>
    std.contract.any_of [std.contract.from_predicate (fun x => x == null), contract],

  OptionalIndex = Nullable Index,
  KeyPosition = { column_index | Number, row_index | Number },
  Key = [| 'NoKey, 'Key Index |],
  KeyMapping = KeyPosition -> Key,

  Board = {
    cols | Array Pin,
    rows | Array Pin,
    # Define either a column-major table or a function of electrical coordinates.
    key_indices | Nullable (Array (Array OptionalIndex)) | default = null,
    keymap_index_for_key | Nullable KeyMapping | default = null,
    passkey | {
      digits | Array Index,
      enter | Index,
      backspace | OptionalIndex | default = null,
      escape | OptionalIndex | default = null,
    },
  },
}
