# Connect a Deye inverter

## Check your hardware

This release targets the single-phase Deye hybrid register map below and a Solarman V5 logger that accepts local TCP connections. A matching brand alone does not guarantee compatibility. Verify the register map for your model and firmware. Three-phase models are unverified.

## Connect over the local network

1. Put the PC and logger on the same trusted network. Find the logger's IP address in your router's device list. Keep its TCP port local to your LAN.
2. Open **Connection**. Turn off **Simulate without contacting the inverter**. Enter the IP and the serial number printed on the **logger**. The inverter has its own, different serial number.
3. Start with TCP port **8899**, Modbus ID **1**, a **3 s** timeout and **5 s** between polls. Change these if your installation uses different settings.
4. Click **Test connection**. Compare charge, home load, battery voltage and grid status with the physical display. A short time offset between samples is normal.
5. Open **Battery** and set the capacity in kWh, reserve, target charge and averaging interval. These preferences change calculations and notifications only.

The app requires no cloud credentials. The logger IP and serial number are saved locally. Share an exported display profile instead of the application data folder.

## Readings and estimates

A dash means a measurement or estimate is unavailable. Zero is a valid reading. **STALE** indicates a previous sample after a communication failure or an excessive delay. The graph breaks at a failed sample.

- Remaining energy is nominal capacity multiplied by the state of charge (SOC) as a fraction.
- Usable energy is nominal capacity multiplied by the fraction above your reserve, with a minimum of zero.
- Runtime divides usable energy by the time-weighted average discharge power. When home load is selected, inverter efficiency is applied once. Battery-side power already includes conversion losses.
- Time to charge uses the energy gap to your target and the measured battery charging power. The estimate requires consecutive readings in the same direction beyond a ±10 W idle band.

These estimates change with load, battery conditions and SOC accuracy.

## Register map

DeyeMonitor opens one TCP connection per poll and closes it between polls. With automatic reconnection enabled, the app waits 850 ms and retries once if the first read times out. A persistent timeout means the logger did not reply in time. It does not indicate a grid outage.

Each poll uses two sequential Modbus RTU FC03 requests wrapped in Solarman V5, covering 150–191 and 79–80. Register 80 is unused. The client checks frame length, sequence, serial, checksum, slave ID, byte count and CRC before accepting a sample.

| Register | Reading | Conversion |
| --- | --- | --- |
| 79 | Grid frequency | Divide by 100 for Hz |
| 150 | Grid voltage | Divide by 10 for V |
| 169 | Grid power | Signed W, positive for import |
| 178 | Home load | Signed W |
| 182 | Battery temperature | Subtract 1000 and divide by 10 for °C |
| 183 | Battery voltage | Divide by 100 for V |
| 184 | SOC | Percent, valid range 0–100 |
| 186–189 | Solar generation | Sum of four PV inputs in W |
| 190 | Battery power | Signed W, positive for discharge |
| 191 | Battery current | Signed value divided by 100 for A |

Grid availability requires both voltage above 180 V and frequency above 45 Hz. Zero grid power alone does not imply an outage. Missing voltage or frequency leaves grid status unknown.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| TCP timeout | Confirm IP, port and Wi-Fi reachability. Try a five-second timeout. |
| Invalid Solarman reply | Check logger serial number and support for V5. |
| Modbus exception or implausible readings | Verify Modbus ID and the register map before relying on the values. |
| Intermittent timeouts | Try a 10 or 30 second interval. Some loggers struggle with multiple clients. |
| Offline after a network change | Check whether DHCP assigned a new address. Use Reconnect in the tray menu. |

Automatic reconnect uses increasing delays up to one minute. Failed partial polls are discarded. The local diagnostic log is named `monitor.log`.

See [Deye Modbus V1.18, pages 19–20](https://forum.iobroker.net/assets/uploads/files/1740513188736-deye_modbus-register-v118.pdf#page=19).
