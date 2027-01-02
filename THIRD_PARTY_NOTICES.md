# Third-party notices

## WCH CH583 EVT SDK

The USB implementation and BLE keyboard services adapt the WCH examples.
Their original source notices are retained in the Rust files:

> Copyright (c) 2021 Nanjing Qinheng Microelectronics Co., Ltd.
> Attention: This software (modified or not) and binary are used for
> microcontroller manufactured by Nanjing Qinheng Microelectronics.

Corresponding source files are available in the [CH583 EVT SDK at 8c44e4d](https://github.com/openwch/ch583/tree/8c44e4d8ee2753bfb25c9d834dfa0b5c840d100d).
The Rust files adapt their behavior and are not verbatim copies.

| Firmware files | Corresponding SDK sources |
| --- | --- |
| `src/{board,usb,usb_hw,usb_proto}.rs` | [`EVT/EXAM/USB/Device/CompoundDev/src/Main.c`](https://github.com/openwch/ch583/blob/8c44e4d8ee2753bfb25c9d834dfa0b5c840d100d/EVT/EXAM/USB/Device/CompoundDev/src/Main.c) |
| `src/ble/{common,hidkbd,scan_response}.rs` | [`APP/hidkbd.c`](https://github.com/openwch/ch583/blob/8c44e4d8ee2753bfb25c9d834dfa0b5c840d100d/EVT/EXAM/BLE/HID_Keyboard/APP/hidkbd.c), [`Profile/hiddev.c`](https://github.com/openwch/ch583/blob/8c44e4d8ee2753bfb25c9d834dfa0b5c840d100d/EVT/EXAM/BLE/HID_Keyboard/Profile/hiddev.c) |
| `src/ble/battservice.rs` | [`Profile/battservice.c`](https://github.com/openwch/ch583/blob/8c44e4d8ee2753bfb25c9d834dfa0b5c840d100d/EVT/EXAM/BLE/HID_Keyboard/Profile/battservice.c) |
| `src/ble/devinfo.rs` | [`Profile/devinfoservice.c`](https://github.com/openwch/ch583/blob/8c44e4d8ee2753bfb25c9d834dfa0b5c840d100d/EVT/EXAM/BLE/HID_Keyboard/Profile/devinfoservice.c) |
| `src/ble/hidkbdservice.rs`, `src/hid_report.rs` | [`Profile/hidkbdservice.c`](https://github.com/openwch/ch583/blob/8c44e4d8ee2753bfb25c9d834dfa0b5c840d100d/EVT/EXAM/BLE/HID_Keyboard/Profile/hidkbdservice.c), [`Profile/hiddev.c`](https://github.com/openwch/ch583/blob/8c44e4d8ee2753bfb25c9d834dfa0b5c840d100d/EVT/EXAM/BLE/HID_Keyboard/Profile/hiddev.c) |

The BLE source paths in the table are under `EVT/EXAM/BLE/HID_Keyboard/`.

The SDK's [root license](https://github.com/openwch/ch583/blob/8c44e4d8ee2753bfb25c9d834dfa0b5c840d100d/LICENSE)
 is reproduced in [LICENSE-APACHE-WCH](LICENSE-APACHE-WCH).
The WCH notice above applies to the adapted source and the resulting binary.

The firmware also statically links the WCH BLE and ISP binary libraries supplied by the pinned HAL.
See the [HAL vendor notices](https://github.com/rgoulter/ch32-rs--ch58x-hal/tree/617064d5c2e1ac9b222116668a4e1d3d38b3230a/vendor)
 for the archive sources, hashes and their original terms.

The application's MIT and Apache 2.0 license files do not replace these notices
 or grant additional rights to use or redistribute the WCH materials.
