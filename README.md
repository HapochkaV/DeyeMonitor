<div align="center">

# DeyeMonitor

**Battery charge, home load and grid status on your Windows 11 taskbar.**

[Download for Windows x64](https://github.com/HapochkaV/DeyeMonitor/releases/latest) · [Connect your inverter](DEYE_INTEGRATION.md) · [Customize the widget](docs/APPEARANCE.md)

<img src="docs/screenshots/widget-demo.png" width="760" alt="DeyeMonitor widget showing 75% charge, 1.9 kW home load, grid online, 7.92 kWh usable, 1.6 kW charging and 1.2 kW solar power">

</div>

DeyeMonitor reads a compatible Deye hybrid inverter over your local network. Keep the numbers you care about next to the system tray. When the grid goes down, the widget can switch from time to full charge to estimated battery runtime.

**macOS is coming soon.** A native menu bar version is planned. The current release is for Windows 11 x64.

## Why use it?

- **See what changed.** Click the widget to check whether the grid is ON or OFF. Three charts show battery charge, home load and battery power for up to the last hour. Hover over a line for details. Gaps show when readings were unavailable.
- **Stay local.** The app connects directly to a Solarman V5 logger. It works without internet access, a cloud account or a separate server.
- **Monitor safely.** The only Modbus operation is reading holding registers (FC03). DeyeMonitor cannot change inverter settings or control charging.
- **Make the space count.** Pick from 19 metrics, reorder them, set thresholds and show each one only when it matters. Save layouts as JSON profiles.
- **Get a heads-up.** Choose separate alerts for grid outages, grid recovery, battery thresholds and logger connectivity.
- **Keep it lightweight.** The native Rust widget uses Windows GDI. The settings window runs only while open.

## Get started

| Windows 11 x64 | Best for |
| --- | --- |
| [Download the installer](https://github.com/HapochkaV/DeyeMonitor/releases/download/v0.1.2/DeyeMonitor-Setup.exe) | Install for your Windows user and launch from Start. |
| [Download the portable ZIP](https://github.com/HapochkaV/DeyeMonitor/releases/download/v0.1.2/DeyeMonitor-Portable.zip) | Extract the entire archive to a writable folder and run `DeyeMonitor.exe`. |

The binaries are unsigned. [Release notes and SHA-256 checksums](https://github.com/HapochkaV/DeyeMonitor/releases/tag/v0.1.2) are available on GitHub.

1. Launch the app. To switch from Russian to English, select **Общие → English**. No restart is needed.
2. Open **Connection**. To try the interface without hardware, enable **Simulate without contacting the inverter**.
3. For live readings, turn simulation off. Enter your logger's local IP address and **logger serial number**. Select **Test connection**.
4. In **Battery**, enter your pack capacity and reserve. The defaults are 14.4 kWh and 20%. These values affect local estimates only.

Left-click the widget for statistics. Right-click for settings, profiles or exit. If the taskbar is crowded, look for the battery icon in the system tray, including hidden icons.

## A closer look

All screenshots use simulated readings. The **DEMO** label is always visible in simulation mode.

### How much energy is left?

At 75% charge, a 14.4 kWh pack holds about 10.8 kWh. With a 20% reserve, about 7.92 kWh is available. The dashboard shows both figures so you can see how much energy is usable before reaching your reserve.

![Grid status and three charts showing simulated battery charge, home load and battery power](docs/screenshots/statistics.png)

### Build your own widget

Drag metrics into place, hide labels, choose units or make a reading conditional. The preview updates as you edit.

![Metric editor with a live taskbar preview and per-metric controls](docs/screenshots/metrics.png)

<details>
<summary><strong>Light theme, fonts and spacing</strong></summary>

![Appearance settings and a light taskbar preview](docs/screenshots/appearance.png)

</details>

<details>
<summary><strong>Grid, battery and connection notifications</strong></summary>

![Individual notification switches and a low battery threshold](docs/screenshots/notifications.png)

</details>

## Compatibility and limits

Tested with a **single-phase Deye hybrid inverter and a Solarman V5 TCP logger**. Check the [register map](DEYE_INTEGRATION.md) before using another model. Three-phase devices and other logger protocols may use different registers.

Estimates depend on the reported state of charge and recent power. If the logger stops responding, the widget marks old readings as stale and suspends estimates. Some loggers time out when multiple clients poll at once. Start with a five-second interval.

## Build from source

Use stable Rust for `x86_64-pc-windows-msvc`, Visual Studio Build Tools with C++ and the Windows SDK. Packaging also requires PowerShell 7 and Inno Setup 6 with English and Russian language files.

```powershell
cargo fmt --check
cargo check --locked
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
.\scripts\package.ps1
```

The installer, portable archive and third-party notices are written to `release\`. See the [changelog](CHANGELOG.md) for version details.

## Feedback

[Report an issue](https://github.com/HapochkaV/DeyeMonitor/issues) with your Windows version, inverter model, logger model and a short description of what happened. Remove serial numbers, IP addresses and personal details from screenshots and logs.

DeyeMonitor is an independent community project. It is not affiliated with Deye or Solarman.
