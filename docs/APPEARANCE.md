# Customize your taskbar

Right-click the widget or the battery tray icon to open **Settings**. Changes apply immediately and save automatically. To switch the interface from Russian, choose **Общие → English**.

## Start with a profile

Choose Minimal, Compact, TrafficMonitor Style, Detailed or Custom under **Profiles**. Duplicate one before experimenting. Switch profiles directly from the context menu.

## Choose metrics

Open **Metrics**, enable the readings you want and drag the handles to reorder them. Select a row or click a value in the preview to change its label, icon, units, precision, font size, padding, colors or minimum width.

| Goal | Metric | Show when |
| --- | --- | --- |
| See the battery estimate during an outage | Runtime | Grid off |
| See how long charging will take | Time to full | Charging |
| Hide solar output at night | Solar | Solar > 0 |
| Hide a value with no reading | Any | If available |

Leave the name blank to use its translated label. Conditional colors take priority over a fixed value color. Change the thresholds in **Appearance**.

## Fit the available space

Choose one row, two rows, compact values or a per-metric layout. A width or height of zero enables automatic sizing. Adjust scale from 50% to 200%. Change fonts, dividers, borders and background transparency in the same section.

Under **General**, monitor 0 is the primary taskbar. Other indices refer to secondary taskbars. The widget can align to either end of a free space. Offsets are constrained to keep system controls clear. The preview and Windows text renderer may differ slightly.

DeyeMonitor attaches to the taskbar when possible so you can still see readings while Start or Search is open. If Windows prevents attachment, the widget uses a separate window.

If the widget disappears, check **Hide widget** and look for the tray icon, including hidden icons. Full-screen applications, auto-hide or a crowded taskbar can temporarily hide it. Try Minimal or reduce spacing. Launching DeyeMonitor again opens settings for the existing instance.

## Share a layout

Under **Profiles**, choose **Export JSON**. Enter a new .json path, or leave the path blank to copy the text. Use **Import JSON** on another PC to add it as a separate profile. The file contains display preferences only. The import limit is 256 KiB and the app supports up to 64 profiles.
