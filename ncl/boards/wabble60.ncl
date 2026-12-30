{
  cols = ["PA4", "PA5", "PA15", "PA14", "PA13", "PA12", "PA11", "PA10"],
  rows = ["PA8", "PA9", "PB15", "PB14", "PB13", "PB12", "PB7", "PB4"],
  # One array per electrical column, in row pin order.
  key_indices = [
    [0, 12, 24, 36, 48, 1, 13, 25],
    [37, 49, 2, 14, 26, 38, 50, 3],
    [15, 27, 39, 51, 4, 16, 28, 40],
    [52, 5, 17, 29, 41, 53, 6, 18],
    [30, 42, 54, 7, 19, 31, 43, 55],
    [8, 20, 32, 44, 56, 9, 21, 33],
    [45, 57, 10, 22, 34, 46, 58, 11],
    [23, 35, 47, 59, null, null, null, null],
  ],
  passkey = {
    digits = [10, 1, 2, 3, 4, 5, 6, 7, 8, 9],
    enter = 55,
    backspace = 23,
    escape = 24,
  },
}
