# Changelog

## 0.1.2 · Taskbar visibility and clearer charts

- Keep readings visible when opening Start or Search on Windows 11. Brief taskbar layout changes no longer immediately hide the widget.
- Check grid status at a glance with **ON** or **OFF**. A dash means the reading is missing or stale.
- Follow charge, home load and battery power on three larger charts. The timeline expands as readings arrive, and gaps stay visible without isolated dots.
- Release the TCP connection between polls and retry the first read once after a receive timeout when automatic reconnection is enabled.

## 0.1.1 · First public release

- The taskbar widget now returns automatically if Windows Explorer covers it. Recovery preserves keyboard focus and works with the tray icon disabled.
- Includes the Windows installer, portable archive, standalone executable and checksums.

## 0.1.0 · Initial Windows build

- Added local Solarman V5 monitoring, battery estimates, one-hour charts and optional alerts.
- Added customizable taskbar metrics, five profiles, a tray menu and a simulator.
- Added English and Russian interfaces with light and dark themes.
