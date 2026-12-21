# DeyeMonitor 0.1.1 for Windows 11 x64

DeyeMonitor displays readings from a compatible single-phase Deye hybrid inverter on your taskbar. It reads data locally and cannot change inverter settings.

1. Launch DeyeMonitor.exe. For the portable edition, extract the full ZIP to a writable directory first. Keep portable.txt next to the executable.
2. Choose **Общие → English** to change the language from Russian.
3. Under **Connection**, try simulation or enter your Solarman V5 logger's IP address and serial number. Use **Test connection**.
4. Under **Battery**, enter your actual capacity and reserve. Defaults are 14.4 kWh and 20%.
5. Left-click the widget to open statistics. Right-click it for settings or exit. The battery icon in the system tray provides access if the widget is hidden.

See [Connection and compatibility](DEYE_INTEGRATION.md) and [Widget customization](docs/APPEARANCE.md).

The installed edition and standalone EXE store settings in %LOCALAPPDATA%\DeyeMonitor. Portable mode stores them under data next to the EXE. History is held in memory and resets on exit. Keep your configuration private when sharing a copy.

Exit the running instance before updating. The uninstaller retains your settings. For the portable edition, disable launch at login before removing the folder.

[GitHub project and updates](https://github.com/HapochkaV/DeyeMonitor)
