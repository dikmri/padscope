# PadScope

**See what Linux receives from your gamepad.**

PadScope is a native gamepad diagnostics tool built with Rust and [kargui](https://github.com/dikmri/kargui). Check buttons, stick centering, trigger travel, and rumble without starting a game.

[日本語](README.ja.md) · [Build and run](#build-and-run) · [Display language](#display-language) · [Connection test](#connection-test) · [Performance](#performance)

<img src="docs/screenshots/input-monitor-en.png" width="660" alt="PadScope showing a connected GameSir Tegenaria Lite, its control layout, and input counters">

## What you can check

| Screen | What it shows |
| --- | --- |
| Input Monitor | Button, D-pad, stick, and trigger activity on a controller diagram, plus received events and checked inputs. |
| Analog | Live stick position and coordinates, trigger travel, and a display-only deadzone. |
| Event Log | The latest 256 events, newest first, with Linux input codes, values, and elapsed time. |
| Diagnostics | Connection type, driver, device nodes, permissions, and observed axis ranges. Run the connection and rumble tests here. |

## Build and run

Use a Linux desktop and **Rust 1.95 or later**. PadScope has been tested on Wayland (Hyprland). kargui also has an X11 backend; PadScope has not been hardware-tested on it.

On Debian and Ubuntu:

```sh
sudo apt install git build-essential pkg-config libfontconfig1-dev libxkbcommon0 fonts-noto-cjk
```

```sh
git clone https://github.com/dikmri/padscope.git
cd padscope
cargo build --locked --release --bin padscope
./target/release/padscope
```

Plug in a USB controller or pair it in your desktop's Bluetooth settings. PadScope detects reconnections automatically. Use the device selector at the top if you have more than one controller.

## Display language

PadScope follows the Linux display language through kargui. It supports English and Japanese and falls back to English for other languages. To override the language for one launch:

```sh
LANGUAGE=en ./target/release/padscope
LANGUAGE=ja ./target/release/padscope
```

## Connection test

Open **Diagnostics → Start Test**. You can check the inputs in any order:

1. Press and release every button and D-pad direction.
2. Move the sticks to both ends of each axis, then let them return to center.
3. Fully press and release the triggers.

Open **Checklist** to see what remains. The test shows **PASS** once every testable input has responded. The current connection determines which inputs are testable; rumble and controls that are not reported separately to Linux do not count.

<img src="docs/screenshots/connection-test-en.png" width="460" alt="PadScope connection-test checklist with individual steps for the D-pad, buttons, and stick axes">

## Controllers and rumble

- **GameSir Tegenaria Lite:** a model-specific front drawing and control layout. Input and rumble were tested over USB in Xbox mode with the Linux `xpad` driver. M, CAPTURE, and rear buttons cannot be tested individually when Linux does not report them as separate inputs.
- **Other gamepads:** use the generic layout when Linux recognizes the controller and PadScope can read its input node. Other models have not been hardware-tested.
- **Rumble:** requires a writable `evdev` node that exposes `FF_RUMBLE`. Test both motors or either motor individually with a 350 ms pulse. Verify the vibration on the controller itself. On the Tegenaria Lite, hold HOME and X (the left face button) for about two seconds to switch to Xbox mode, then wait for it to reconnect.

PadScope uses the existing Linux kernel drivers. It prefers `evdev` (`/dev/input/event*`) and can fall back to `joydev` (`/dev/input/js*`) for input. `joydev` does not provide rumble. PadScope does not replace or modify drivers or firmware.

If a detected controller does not respond, open **Diagnostics → Device & Permissions** to see the node and the error. Run PadScope as a normal user and check the device's udev rules or desktop-session ACLs if access is denied.

## Performance

PadScope handles input and hotplug events as they arrive and coalesces screen updates when input is busy. It uses a native kargui window, with no bundled browser.

Baseline: Core i5-6300U, Linux x86-64 / Wayland (Hyprland), one USB gamepad, release build using kargui 0.4.0 from crates.io.

| Metric | Measured |
| --- | ---: |
| Process launch to window open | **82 ms** median (5 warm launches, 75–109 ms) |
| Idle memory | **30.3 MiB RSS** (20.6 MiB PSS) |
| Idle CPU | **0.020%** of one core (5-second sample) |
| Release executable | **13.8 MiB** (unstripped) |

These results are from one machine. Cold startup and input-to-screen latency were not measured.

## Development

```sh
cargo test --locked --release --bin padscope
```

kargui is pinned to an upstream commit that includes the connection-test scroll redraw fix ([kargui #2](https://github.com/dikmri/kargui/pull/2)). The crates.io 0.4.0 release does not include that fix.
