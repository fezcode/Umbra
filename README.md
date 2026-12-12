<p align="center"><img src="docs/images/logo.png" width="96" height="96" alt="Umbra logo: a crescent moon on a dark disc"></p>

<h1 align="center">Umbra</h1>

<p align="center"><b>An OLED screen protector for Windows, macOS and Linux.</b><br>
Run it when you leave your desk. Press a key or move the mouse to come back.</p>

<p align="center">
  <a href="https://github.com/fezcode/Umbra/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/fezcode/Umbra?label=release&color=96B9FF"></a>
  <a href="https://github.com/fezcode/Umbra/actions/workflows/ci.yml"><img alt="Build status" src="https://img.shields.io/github/actions/workflow/status/fezcode/Umbra/ci.yml?branch=main&label=build"></a>
  <img alt="Windows, macOS and Linux" src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-0A84FF">
  <img alt="Written in Rust" src="https://img.shields.io/badge/built%20with-Rust-B7410E">
  <a href="LICENSE"><img alt="MIT License" src="https://img.shields.io/badge/license-MIT-8E8E93"></a>
</p>

<p align="center">
  <a href="#install">Install</a> &nbsp;·&nbsp;
  <a href="#use">Use</a> &nbsp;·&nbsp;
  <a href="#scenes">Scenes</a> &nbsp;·&nbsp;
  <a href="#settings">Settings</a> &nbsp;·&nbsp;
  <a href="#platform-support">Platforms</a> &nbsp;·&nbsp;
  <a href="#build-from-source">Build</a>
</p>

<p align="center"><img src="docs/images/clock.png" alt="The Clock scene: a dim clock and date drifting on a black screen"></p>

An unlit OLED pixel does not wear. Umbra covers every monitor in true black the moment you ask, stays
above everything else on screen, and gets out of the way as soon as you touch the keyboard or mouse.
It is one small executable with nothing to install and no runtime to download.

## Highlights

- **True black by default.** The default scene lights no pixels at all, on every monitor.
- **Optional scenes that still protect.** Clock, Stars, Message and Wash are capped in brightness, never
  hold still, and fall back to black after a few minutes.
- **Three ways to start it.** Run it directly, press a global hotkey, or let it start by itself when the
  computer has been idle.
- **Wake rules you choose.** Any key, one specific key, a key held down, a click, or a deliberate mouse
  movement that a bumped desk will not trigger.
- **Per-monitor control.** Cover all monitors or only some, and give each one its own scene.
- **One file.** A single executable for each platform, around 7 MB, with its font built in.

## Install

Download the file for your system from the [latest release](https://github.com/fezcode/Umbra/releases/latest):

| System | File |
| --- | --- |
| Windows 10 and 11, 64-bit | `Umbra-windows-x64.exe` |
| macOS 11 and later, Apple silicon and Intel | `Umbra-macos-universal` |
| Linux, 64-bit | `Umbra-linux-x64` |

On Windows, run the file. On macOS and Linux, make it executable first:

    chmod +x Umbra-macos-universal
    xattr -d com.apple.quarantine Umbra-macos-universal    # macOS only: the file is not notarised

You can rename the file to `umbra` and put it anywhere on your `PATH`. The examples below assume you did.

## Use

    umbra                  protect now, exit on wake
    umbra --tray           stay in the tray: hotkey, idle auto-start, settings menu
    umbra --settings       open the settings window
    umbra --scene Clock --set MaxBrightnessPercent=8 --set Monitors=1,3

In tray mode Umbra waits quietly in the notification area. Press `Ctrl+Alt+B` to protect at once,
double-click the icon, or leave the computer alone for five minutes. If Umbra is already in the tray,
a plain `umbra` tells that instance to protect now instead of starting a second one.

| Option | What it does |
| --- | --- |
| `--scene <name>` | Black, Clock, Stars, Message or Wash, for this run only |
| `--set Key=Value` | Override any setting for this run; repeatable |
| `--config <path>` | Use another settings file |
| `--print-config` | Print the effective settings as JSON |
| `--help-config` | List every setting with its default and meaning |
| `--shot <file.png>` | Render the scene to a PNG instead of the screen, with `--size WxH` and `--at <seconds>` |
| `--icon <file.png>` | Write the Umbra logo as a square PNG |
| `--help`, `--version` | The usual |

## Scenes

<table>
  <tr>
    <td width="33%"><img src="docs/images/stars.png" alt="The Stars scene"></td>
    <td width="33%"><img src="docs/images/message.png" alt="The Message scene"></td>
    <td width="33%"><img src="docs/images/wash.png" alt="The Wash scene"></td>
  </tr>
  <tr>
    <td><b>Stars</b><br>Small points that fade in, fade out, and reappear somewhere else.</td>
    <td><b>Message</b><br>A line of text for whoever walks past, drifting like the clock.</td>
    <td><b>Wash</b><br>One dim colour across the whole screen, moving slowly round the colour wheel.</td>
  </tr>
</table>

**Black** is the default and the only scene with no wear at all. **Clock** is the picture at the top of
this page. Every lit scene obeys the same three rules: brightness is capped by `MaxBrightnessPercent`,
content keeps moving so no pixel stays lit for long, and after `BlackAfterMinutes` the screen goes
black anyway. Wash is the exception worth knowing about: it lights every pixel evenly, so it spreads
wear rather than avoiding it.

The pictures here are brighter than the defaults so that they show up on a web page.

## Settings

<p align="center"><img src="docs/images/settings.png" width="520" alt="The settings window, listing every setting with its description"></p>

`umbra --settings` opens a window with every setting, a search box, and a **Try it** button that runs
protection with the values on screen without saving them. The same settings live in a JSON file that
you can edit by hand; comments and trailing commas are allowed.

| System | Settings file |
| --- | --- |
| Windows | `%APPDATA%\fezcode\Umbra\settings.json` |
| macOS | `~/Library/Application Support/fezcode/Umbra/settings.json` |
| Linux | `~/.config/fezcode/Umbra/settings.json` |

The settings most people change:

| Setting | Default | Meaning |
| --- | --- | --- |
| `Scene` | `Black` | What covers the screen |
| `Monitors` | `all` | `all`, `primary`, or a list such as `1,3` |
| `MonitorScenes` | empty | Per-monitor scenes, for example `2=Clock;3=Stars` |
| `MaxBrightnessPercent` | `12` | Brightness cap for everything a scene draws |
| `BlackAfterMinutes` | `15` | When any scene falls back to black; `0` for never |
| `WakeKey` | `Any` | `Any`, or one key such as `Escape`, `Space` or `F12` |
| `WakeHoldMs` | `0` | How long the key must be held before waking |
| `MouseMoveThresholdPx` | `40` | How far the mouse must travel in one motion to wake |
| `LockOnWake` | `false` | Lock the session when protection ends |
| `IdleStartMinutes` | `5` | Tray mode: start after this much idle time; `0` for never |
| `Hotkey` | `Ctrl+Alt+B` | Tray mode: global hotkey that starts protection |
| `StartAtLogin` | `false` | Launch Umbra in the tray when you sign in |

`umbra --help-config` prints the full list, around forty settings, each with its default and a
one-line explanation. Clock and date formats use pattern letters such as `HH:mm`, `h:mm tt` and
`dddd d MMMM`.

## Platform support

The cover, all five scenes, wake rules, the tray icon, the settings window and start-at-login work on
all three systems. A few features depend on what each system allows:

| Feature | Windows | macOS | Linux (X11) | Linux (Wayland) |
| --- | --- | --- | --- | --- |
| Fade in and out | Yes | Yes | Instant | Instant |
| Global hotkey | Yes | Yes | Yes | No |
| Idle auto-start | Yes | Yes | Yes | No |
| Skip idle start during full-screen apps | Yes | No | No | No |
| Wake on mouse movement over uncovered monitors | Yes | No | No | No |
| Keep the computer awake | Yes | Yes, with `caffeinate` | Yes, with `systemd-inhibit` | Yes, with `systemd-inhibit` |
| Power displays off | Yes | Yes, with `pmset` | Yes, with `xset` | No |
| Lock on wake | Yes | When a password is required after display sleep | Yes, with `loginctl` | Yes, with `loginctl` |

On Linux the tray icon needs a desktop that shows StatusNotifier items; GNOME needs the AppIndicator
extension for that. The Windows build is the one in daily use. The macOS and Linux builds are compiled
and unit-tested by CI on every change, but have had far less hands-on use, so reports are welcome.

## Build from source

Umbra is written in Rust. With a current [Rust toolchain](https://rustup.rs) installed:

    cargo test
    cargo build --release

The executable is `target/release/umbra` (`umbra.exe` on Windows). No system libraries are needed at
build time on any platform. Pushing a tag such as `v0.2.0` makes CI build all three executables and
publish them as a release.

| Path | What is there |
| --- | --- |
| `src/logic.rs` | Wake detection, drift, monitor selection, key names: pure functions with tests |
| `src/render.rs` | The scenes, drawn into a plain pixel buffer |
| `src/session.rs` | One stretch of protection: cover windows, wake input, cleanup |
| `src/app.rs`, `src/tray.rs` | The event loop, tray icon, menu and hotkey |
| `src/platform.rs` | Everything that differs between Windows, macOS and Linux |
| `src/settings.rs`, `src/settings_ui.rs` | The settings, their file, and their window |

## License

Umbra is released under the [MIT License](LICENSE). The built-in font is Lato Light, used under the
[SIL Open Font License](assets/Lato-OFL.txt).
