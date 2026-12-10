# Production banner for PL/SQL Developer

Shows a red banner on the title bar of PL/SQL Developer for as long as the connection you are working on is a production database, naming the database and the user:

```text
PRODUCTION · SALES · scott
PRODUCTION · SALES · scott[APP_OWNER]
PRODUCTION · HR · SYS as SYSDBA
```

PL/SQL Developer's own connection colours show *that* a window is on production. The banner adds *which* database and *as whom*, in one fixed place.

- A thin line along the whole top edge of the main window, with the label in the middle of the title bar.
- It follows the main window when that moves, changes size, is minimised, restored or maximised, and goes behind other applications together with it.
- Clicks go through it and it never takes the focus, so everything under it keeps working.
- No banner on any other database, or when logged off.
- Which databases are production is a setting; nothing is built in.

## Which connection it shows

The connection of the **active window** (SQL, Test, Command window and so on), because that is where the next statement runs. With no such window open, the **main connection** (the one the object browser uses).

So with a SQL window on a test database in front, there is no banner even when the object browser is on production: watch for that when working in the browser. Switch to a production window and the banner is back.

The banner changes when PL/SQL Developer reports a logon, a logoff, another active window or another connection for a window. It also re-checks once a second, so anything PL/SQL Developer does not report is caught within a second.

## Requirements

- **PL/SQL Developer 12 or later, 64-bit**, on Windows 10 or later. Per-window connections need version 9, which every supported version has.

## Install

1. Download `ProdBanner.dll` from the release (and `SHA256SUMS`, to check it: `certutil -hashfile ProdBanner.dll SHA256` in a Command Prompt should print the same hash).
2. Close PL/SQL Developer.
3. Copy `ProdBanner.dll` into the `PlugIns` folder of your installation, e.g. `C:\Program Files\PLSQL Developer 17\PlugIns\`. Windows asks for administrator rights, as for any change under Program Files.
4. Create the settings file below, naming your production databases. Without it the banner never shows.
5. Start PL/SQL Developer. The plug-in has no button; it is listed as **Production banner** under **Configure > Plug-Ins**, where it can be switched off.

To uninstall, close PL/SQL Developer and delete `ProdBanner.dll` from the `PlugIns` folder.

## Settings

`%APPDATA%\plsqldev-plugins\banner.ini` (paste `%APPDATA%\plsqldev-plugins` into the Explorer address bar; create the folder and the file if they are missing):

```ini
# Databases that count as production
production=SALES,HR
```

| Key | Default | Meaning |
|---|---|---|
| `production` | empty | Comma-separated database names, as you type them in the logon dialog (the TNS alias). Exact names, upper or lower case does not matter. `SALES` does not match `SALES2` or `SALES.WORLD`: list every name you log on with. |
| `label` | `PRODUCTION` | The first word of the banner. |
| `color` | `#D32F2F` | Background, as `#RRGGBB`. The default red reads on dark and light themes. |
| `textcolor` | `#FFFFFF` | Text colour, as `#RRGGBB`. |
| `align` | `center` | Where the label sits on the title bar: `left`, `center` or `right` (right leaves the minimise, maximise and close buttons free). |
| `height` | `0` | Height of the label in pixels at 100 % display scaling; `0` means the height of a standard title bar. |

A change to the file is picked up within a second, without restarting PL/SQL Developer. The file holds no secret.

## Privacy and safety

- The plug-in reads the user name, database name and connect-as role of connections from PL/SQL Developer. It never reads the password, writes nothing to disk and opens no network connection.
- An internal error is caught inside the plug-in: the banner may then be missing, PL/SQL Developer keeps running. Do not rely on the banner alone before running something destructive.

## Troubleshooting

| What you see | Likely cause and fix |
|---|---|
| No banner on a production database | The name in `production=` differs from the database name of the connection (see the window's connection list for the exact name), or `banner.ini` is in another folder or has another name (`banner.ini.txt`). |
| No banner at all, plug-in not listed under **Configure > Plug-Ins** | The DLL is in the PlugIns folder of another installation or of the 32-bit version. |
| The label hides something on the title bar | Move it with `align=`, or make it lower with `height=`. |
| The label sits a little too high or low on a themed title bar | Set `height=` to the title bar's height in pixels at 100 % scaling. |

## Building from source

See the [repository README](../README.md#building-from-source). The code:

- `src/lib.rs`: settings, production matching, banner text, and the functions PL/SQL Developer calls.
- `src/window.rs`: the banner window (Windows only).
- `examples/banner_harness.rs`: runs the built DLL against a stand-in window with made-up connections and checks that the banner shows, hides and follows the window; no PL/SQL Developer or database needed.

```bash
cargo xwin build --release -p banner_plsqldev --example banner_harness
# copy banner_harness.exe and banner_plsqldev.dll to a Windows folder, then:
banner_harness.exe banner_plsqldev.dll
```
