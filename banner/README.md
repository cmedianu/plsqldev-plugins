# Connection banner for PL/SQL Developer

Shows a banner on the title bar of PL/SQL Developer naming the database and the user of the connection you are working on, in the colour of its environment: red for production, green for development, and so on.

```text
PRODUCTION · SALES · scott
PRODUCTION · HR · SYS as SYSDBA
DEVELOPMENT · SALESDEV · scott[APP_OWNER]
```

PL/SQL Developer's own connection colours show *what kind* of database a window is on. The banner adds *which* database and *as whom*, in one fixed place.

- A thin line along the whole top edge of the main window, with the label in the middle of the title bar.
- It follows the main window when that moves, changes size, is minimised, restored or maximised, and goes behind other applications together with it.
- Clicks go through it and it never takes the focus, so everything under it keeps working.
- Which database belongs to which environment is a setting; nothing is built in. A database in no environment gets a plain grey banner (or none, if you prefer).
- No banner when logged off.

## Which connection it shows

The connection of the **active window** (SQL, Test, Command window and so on), because that is where the next statement runs. With no such window open, the **main connection** (the one the object browser uses).

So with a SQL window on a development database in front, the banner is the green one even when the object browser is on production: watch for that when working in the browser. Switch to a production window and the red banner is back.

The banner changes when PL/SQL Developer reports a logon, a logoff, another active window or another connection for a window. It also re-checks once a second, so anything PL/SQL Developer does not report is caught within a second.

## Requirements

- **PL/SQL Developer 12 or later, 64-bit**, on Windows 10 or later. Per-window connections need version 9, which every supported version has.

## Install

1. Download `ProdBanner.dll` from the release (and `SHA256SUMS`, to check it: `certutil -hashfile ProdBanner.dll SHA256` in a Command Prompt should print the same hash).
2. Close PL/SQL Developer.
3. Copy `ProdBanner.dll` into the `PlugIns` folder of your installation, e.g. `C:\Program Files\PLSQL Developer 17\PlugIns\`. Windows asks for administrator rights, as for any change under Program Files.
4. Create the settings file below, naming your databases by environment. Without it every connection gets the plain grey banner.
5. Start PL/SQL Developer. The plug-in has no button; it is listed as **Connection banner** under **Configure > Plug-Ins**, where it can be switched off.

To uninstall, close PL/SQL Developer and delete `ProdBanner.dll` from the `PlugIns` folder.

## Settings

`%APPDATA%\plsqldev-plugins\banner.ini` (paste `%APPDATA%\plsqldev-plugins` into the Explorer address bar; create the folder and the file if they are missing):

```ini
# <environment>=<databases>
production=SALES,HR
test=SALEST,HRT
development=*DEV,SCRATCH
```

Each line names an environment and lists its databases, comma-separated, as you type them in the logon dialog (the TNS alias). Upper or lower case does not matter. Names are exact: `SALES` does not match `SALES2` or `SALES.WORLD`. `*` stands for any run of characters and `?` for exactly one, so `*DEV` covers every name ending in DEV. Environments are tried from the top of the file and the first that lists the database wins, so put production first.

The environment's name in capitals is the banner's first word. You may use any names; the colour follows the name:

| Environment name | Colour |
|---|---|
| `production`, `prod`, `live` | red `#D32F2F` |
| `test`, `qa`, `uat`, `staging`, `stage`, `acceptance`, `preprod`, `preproduction` | orange `#E65100` |
| `development`, `dev`, `sandbox`, `local` | green `#2E7D32` |
| any other name | blue `#1565C0` |
| a database in no environment | grey `#455A64`, no first word |

The text is white. All of these read on dark and light themes. To change them:

| Key | Default | Meaning |
|---|---|---|
| `<environment>.label` | the name in capitals | The banner's first word for that environment; empty for none. |
| `<environment>.color` | by name, see above | Background, as `#RRGGBB`. |
| `<environment>.textcolor` | `#FFFFFF` | Text colour, as `#RRGGBB`. |
| `unlisted` | `show` | `hide`: no banner for databases in no environment. |
| `unlisted.label`, `unlisted.color`, `unlisted.textcolor` | none, `#455A64`, `#FFFFFF` | The banner for those databases. |
| `align` | `center` | Where the label sits on the title bar: `left`, `center` or `right` (right leaves the minimise, maximise and close buttons free). |
| `height` | `0` | Height of the label in pixels at 100 % display scaling; `0` means the height of a standard title bar. |

For example, a banner for production only, with another word:

```ini
production=SALES,HR
production.label=LIVE
unlisted=hide
```

A change to the file is picked up within a second, without restarting PL/SQL Developer. The file holds no secret.

## Privacy and safety

- The plug-in reads the user name, database name and connect-as role of connections from PL/SQL Developer. It never reads the password, writes nothing to disk and opens no network connection.
- An internal error is caught inside the plug-in: the banner may then be missing, PL/SQL Developer keeps running. Do not rely on the banner alone before running something destructive.

## Troubleshooting

| What you see | Likely cause and fix |
|---|---|
| A grey banner without a first word on a database you listed | The name in `banner.ini` differs from the database name of the connection (the banner shows the exact name), or `banner.ini` is in another folder or has another name (`banner.ini.txt`). |
| The wrong environment | An earlier line of `banner.ini` matches the database too, usually through a wildcard: put the more specific line first. |
| No banner at all, plug-in not listed under **Configure > Plug-Ins** | The DLL is in the PlugIns folder of another installation or of the 32-bit version. |
| The label hides something on the title bar | Move it with `align=`, or make it lower with `height=`. |
| The label sits a little too high or low on a themed title bar | Set `height=` to the title bar's height in pixels at 100 % scaling. |

## Building from source

See the [repository README](../README.md#building-from-source). The code:

- `src/lib.rs`: settings, environment matching, banner text, and the functions PL/SQL Developer calls.
- `src/window.rs`: the banner window (Windows only).
- `examples/banner_harness.rs`: runs the built DLL against a stand-in window with made-up connections and checks that the banner shows, hides and follows the window; no PL/SQL Developer or database needed.

```bash
cargo xwin build --release -p banner_plsqldev --example banner_harness
# copy banner_harness.exe and banner_plsqldev.dll to a Windows folder, then:
banner_harness.exe banner_plsqldev.dll
```
