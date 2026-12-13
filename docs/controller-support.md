# Controller Support Architecture

MKTrainerVI reads controller input across three cooperating input layers and merges them into one canonical button bitmask (`PAD_*` in `core/src/hotkey.rs`). All layers map face buttons **by physical position** so every controller works identically with the menu (`Cross` / `B` on Nintendo = `A`, `Circle` / `A` on Nintendo = `B`, `Square` / `Y` on Nintendo = `X`, `Triangle` / `X` on Nintendo = `Y`).

---

## Input Layers

`hotkey::pad_mask()` ORs together the masks from all three sources while the game window is focused:

1. **Microsoft GameInput (`core/src/gameinput.rs`)**
   - Dynamically loads `GameInput.dll` (the launcher's own DLL if present, or `C:\Windows\System32\GameInput.dll`) and calls `GameInputCreate` using the GDK v0 COM layout (`IGameInput::GetCurrentReading` slot 4, `IGameInputReading::GetGamepadState` slot 22).
   - Latches the last good reading for 250 ms to ride out transient service hiccups and applies trigger hysteresis (`60/255` on, `30/255` off).
   - **Menu-navigation input filter:** While the controller drives the menu (`padmenu::driving()`, activated via `R1`/`RB` + D-pad Left or **Settings > Engage Controller**), a self-contained x86-64 stub on `IGameInputReading::GetGamepadState` masks menu navigation buttons (`D-pad`, `A`, `B`, `Y`) from the game (with a 180 ms release tail on close) so D-pad Up never opens the in-game phone and menu inputs never leak into gameplay. The stub holds no pointers into `mktrainervi_core.dll` and resets immediately on unload or hot-reload.
   - Gracefully disables itself if `GameInput.dll` or `GameInputSvc` is absent (such as on older Windows 10 builds or under Wine/Proton without a launcher GameInput DLL).

2. **Direct HID Reader (`core/src/padmenu.rs`)**
   - Background thread polling every 15 ms and rescanning HID interfaces every 2 seconds via `SetupDiGetClassDevsW` + `HidD_GetHidGuid`.
   - Handles native PlayStation, Nintendo, licensed, and generic DirectInput controllers without requiring DS4Windows, Steam Input, or XInput wrappers.
   - **Coexistence with launchers (Darner, Larp, Vodka, VIctory):** Interfaces are probed with `dwDesiredAccess = 0` first to inspect `HidD_GetAttributes` and `HidP_GetCaps` without touching keyboards, mice, or audio endpoints. Confirmed Gamepad (`0x01:0x05`) and Joystick (`0x01:0x04`) collections are opened **`GENERIC_READ` + `FILE_SHARE_READ | FILE_SHARE_WRITE` only** — never `GENERIC_WRITE` — so the launcher's own reads, rumble, light bar, and DualSense adaptive triggers are never disturbed.

3. **XInput (`core/src/hotkey.rs`)**
   - Polls slots `0..4` via `xinput1_4.dll` / `xinput1_3.dll` / `xinput9_1_0.dll` for Xbox controllers, Steam Input virtual pads, DS4Windows/DSX virtual Xbox pads, and Proton/Wine XInput devices.

---

## Supported HID Protocols & Report Formats

### Why Raw Byte Parsers Are Needed for Sony & Switch Controllers

Windows' descriptor-driven HID parser (`HidP_GetUsages` / `HidP_GetUsageValue`) works well for USB boot/standard descriptors, **but fails on enhanced Bluetooth reports**:
- When a **DualSense** connects over Bluetooth, it starts in basic compatibility report `0x01`. As soon as a game or launcher (e.g. Darner, Larp, SDL3) reads calibration feature report `0x05` or writes rumble/lightbar/trigger data, the controller switches to **Enhanced Bluetooth Report `0x31`** (78 bytes).
- In the DualSense Bluetooth HID descriptor, Report `0x31` is declared as an opaque vendor-defined array (`Usage Page 0xFF00`) with **no** standard `Button` (`0x09`) or `Hat Switch` (`0x39`) usages. Passing `0x31` to `HidP_GetUsages` returns no buttons.
- **DualShock 4** over Bluetooth has the same behavior with enhanced **Report `0x11`**, and **Nintendo Switch Pro** has proprietary full reports (`0x30` / `0x21` / `0x31`).

To handle all of these reliably, `padmenu.rs` classifies known VID/PIDs via `HidD_GetAttributes` (with path `vid_`/`pid_` parsing as fallback) and decodes their raw report bytes first:

| Controller | VID:PID | Protocol | Report IDs Handled |
|---|---|---|---|
| **DualSense / DualSense Edge** | `054c:0ce6`, `054c:0df2` | `Protocol::DualSense` | `0x01` USB (64B full), `0x01` BT (78B short/DS4 layout), `0x31` BT (78B enhanced full) |
| **DualShock 4 (v1, v2, Wireless Adapter)** | `054c:05c4`, `054c:09cc`, `054c:0ba0` | `Protocol::Ds4` | `0x01` USB / BT short, `0x11` BT enhanced full |
| **Nintendo Switch Pro / 8BitDo Switch Mode** | `057e:2009` | `Protocol::SwitchPro` | `0x30` / `0x21` / `0x31` full mode, `0x3F` simple BT HID |
| **Licensed PS4/PS5 Pads** | `0e6f:0257` (Victrix Pro BFG), `0c12:*` (Brook/Zeroplus), `146b:*` (Nacon), `9886:*` (Astro C40) | `Protocol::Generic` (`Family::Ps`) | Decoded via `HidP_*` with PlayStation face order |
| **Other Nintendo HID Pads** | `057e:*` | `Protocol::Generic` (`Family::Nintendo`) | Decoded via `HidP_*` with Nintendo face order |
| **Generic DirectInput / Xbox / Wine HID Pads** | Any other Gamepad/Joystick collection | `Protocol::Generic` (`Family::XInput`) | Decoded via `HidP_*` with Xbox face order and `LogicalMin`-normalized hat switches (supports both `0..7` and `1..8` hats) |

If a known protocol receives an unrecognized Report ID (for example, a virtualized/translated HID report under Wine/Proton), `report_mask()` automatically falls back to `HidP_*` descriptor decoding.

---

## Polling, Queue Draining & Stability

- **Ring-buffer draining (`MAX_DRAIN = 32`):** High-rate controllers (such as DualSense at 250–1000 Hz) outpace a 15 ms poll loop. `read_pads()` drains all immediately-available queued reports each tick until `ReadFile` returns `ERROR_IO_PENDING`, keeping input latency minimal and ensuring quick combos like `R1 + D-pad Left` are never lost behind stale packets.
- **Pinned `OVERLAPPED` storage:** Each open device lives in a `Box<Pad>` so pending async `ReadFile` buffers and `OVERLAPPED` structs never move in memory when `rescan()` grows the `Vec`.
- **Clean disconnect & cancellation:** On device error, the pad is marked `disconnected` and dropped on the next rescan rather than decoding a zeroed buffer. `close_pad()` calls `CancelIoEx` and waits for `GetOverlappedResult(..., TRUE)` before freeing the buffer.
- **State latching & debounce:** The last decoded mask is held for up to `500 ms` (`STALE`) between reports so held buttons never flicker. D-pad navigation uses a `90 ms` release debounce (`RELEASE`), `450 ms` repeat delay, and `160 ms` repeat interval, and swallows buttons held during the open/close combo until released (`stale`).

---

## Linux / Wine / Proton Notes

- **XInput & Steam Input:** Under Proton / Steam Deck, Steam Input and `winebus.sys` expose most controllers as XInput devices, which `hotkey.rs` picks up automatically.
- **Native HID (`hidraw`):** When a controller is passed through via `winebus.sys` / `hidraw`, `open_pad()` uses `HidD_GetAttributes` for VID/PID detection (avoiding brittle device-path assumptions), `hat_bits_with_min()` handles 1-based hat switches common in Linux/DirectInput descriptors, and unknown report IDs fall back to `HidP_*`.
- **GameInput:** If `GameInput.dll` is not present in the Wine prefix, `gameinput.rs` logs that it is unavailable and steps aside cleanly.

---

## Troubleshooting (`mktrainervi.log`)

When diagnosing controller issues, check `mods\mktrainervi\mktrainervi.log` for these lines:

- `pad: GameInput ready, some/no pads visible ...` — shows whether GameInput initialized and saw devices.
- `pad: opened DualSense (054c:0ce6, report 78B)` — confirms the HID reader opened the pad, which protocol it selected, and its input report length (`64B` = USB, `78B` = Bluetooth).
- `pad: N gamepad interface(s) open (any pad Windows knows)` — logged whenever the count of open HID gamepad interfaces changes (plug/unplug). If this is `0` while a controller is connected, another tool (such as HidHide or an exclusive-mode remapper) is hiding the HID device; in that case, XInput should pick up the virtual Xbox controller instead.
- `pad: R1 / RB + D-pad left, the controller drives the menu` — confirms the open combo was received and menu control is active.
