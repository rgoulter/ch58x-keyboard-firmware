# USB diagnostics

The firmware exposes a read-only vendor-defined HID feature report alongside the keyboard interface.
On Linux, read the matching hidraw device with:

```sh
just status
```

The command requires read access to the device.
It does not send keys or display passkeys.

The report contains initialization and advertising status,
 GAP events, passkey request counts, TMOS pump count and connection parameter request status.
The decoder is in `tools/read_status.py`.

The firmware advertises a preferred BLE connection interval of 10 ms,
 zero peripheral latency and a supervision timeout of 5 s.
It may request these parameters after the encrypted connection settles.
