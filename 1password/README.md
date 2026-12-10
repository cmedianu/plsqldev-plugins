# 1Password plug-in for PL/SQL Developer

Log on to Oracle from PL/SQL Developer with credentials kept in 1Password. A **1Password** button lists your database accounts from 1Password; pick one and the plug-in reads the password through the 1Password CLI and logs you on. Passwords are never typed, never saved in PL/SQL Developer and never written to disk by the plug-in.

- One row per way to log on: each account, plus one row per schema your own login proxies into (`scott[APP_OWNER]`).
- Search across database, user, proxy schema and item name; Enter or a double-click connects.
- `SYS` logs on as SYSDBA by default.
- The account list is cached, so opening the dialog is instant; refresh one database or everything when items change.
- 1Password asks for your approval (Windows Hello) once per PL/SQL Developer instance.

## Requirements

- **PL/SQL Developer 12 or later, 64-bit**, on Windows.
- **1Password for Windows** (the desktop app), signed in, with:
  - **Settings > Developer > Integrate with 1Password CLI** switched on;
  - **Settings > Security > Unlock using Windows Hello** switched on (otherwise each approval asks for your account password instead of a fingerprint, face or PIN).
- **The 1Password CLI for Windows** (`op.exe`) on the PATH, e.g. `winget install AgileBits.1Password.CLI`. Check in a new Command Prompt with `op.exe --version`.
- An **Oracle client** that PL/SQL Developer already uses, with the databases you want in `tnsnames.ora`.

## Install

1. Download `1Password.dll` from the release (and `SHA256SUMS`, to check it: `certutil -hashfile 1Password.dll SHA256` in a Command Prompt should print the same hash).
2. Close PL/SQL Developer.
3. Copy `1Password.dll` into the `PlugIns` folder of your installation, e.g. `C:\Program Files\PLSQL Developer 17\PlugIns\`. Windows asks for administrator rights, as for any change under Program Files.
4. Start PL/SQL Developer. A **1Password** button appears in the **Logon** group of the **Plug-Ins** ribbon tab. If it does not, tick **1Password connections** under **Configure > Plug-Ins** and restart.

To uninstall, close PL/SQL Developer and delete `1Password.dll` from the `PlugIns` folder. The plug-in's own files are listed under [Files](#files).

Optional: to have PL/SQL Developer start without its logon dialog, so you log on through the plug-in, add the line `nologon=1` to `%APPDATA%\PLSQL Developer 17\params.ini` (use your version number).

## How your items must look

The plug-in lists an item only when all of these hold:

| Requirement | Detail |
|---|---|
| **Tag** | `oracle` (another tag, or none, is a [setting](#settings)). The tag filter is applied by 1Password, so untagged items are never seen. |
| **Category** | **Database** (recommended) or **Login**. Login items work too, but 1Password keeps asking them for a website. |
| **Title** | `<DB> DB` or `<DB> DB <SCHEMA>`, where `<DB>` is the TNS alias, e.g. `SALES DB`, `SALES DB SYS`. Exactly one space around `DB`; `<DB>` itself has no spaces. Any other title only works for a Database item holding several accounts (see below). |
| **Fields** | `username` and `password` (the built-in ones). Optional: a text field `proxies` on your own login. |
| **Vault** | Any vault (all are searched), unless the [settings](#settings) name vaults. |

Only the username, password and `proxies` field are read; server, port and database fields are not used, because `<DB>` from the title is looked up in `tnsnames.ora`.

### One item per account

The title says which database and account it is:

| Title | What it is | Logs on as |
|---|---|---|
| `SALES DB` | your own login on the database whose TNS alias is `SALES` | the item's username |
| `SALES DB API_USER` | a schema with its own password | the item's username (or `API_USER` if the item has none) |
| `SALES DB SYS` | the SYS account | SYS, as SYSDBA by default |

To proxy into other schemas with your own login, add a **text** field named **`proxies`** to the item, with the schemas separated by commas. Spaces and empty entries are ignored, so `APP_OWNER, APP_SEC,ETL` and `APP_OWNER,APP_SEC,,ETL` read the same. Each schema becomes its own row, logging on as `scott[APP_OWNER]` (the user needs the matching proxy grant in the database: `ALTER USER APP_OWNER GRANT CONNECT THROUGH scott`).

### One item holding several accounts

A tagged Database item whose title does not follow the shapes above, e.g. `MYADB Oracle ADB`, can hold several accounts, one per **section** that has a `username` and a `password` field. Each such section is a row, shown as `MYADB Oracle ADB / <section>`; the item's own username and password are a row too, unless a section repeats that username. A `proxies` field inside a section gives that account proxy rows.

The database is the item's **alias** field (a TNS alias, e.g. `myadb_medium`); without one, the plug-in connects to `server:port/database` (Easy Connect) from the item's built-in fields.

## Using it

Click **1Password** on the Plug-Ins tab. The dialog shows a table with one row per logon:

| Database | User | Proxy to | 1Password item |
|---|---|---|---|
| HR | scott | | HR DB |
| HR | scott[HR_APP] | HR_APP | HR DB |
| SALES | API_USER | | SALES DB API_USER |
| SALES | scott | | SALES DB |
| SALES | scott[APP_OWNER] | APP_OWNER | SALES DB |
| SALES | SYS | | SALES DB SYS |

Rows are sorted by database, then user, then proxy schema.

- **Search:** type words in the box; a row stays when every word appears in one of its columns (`sales sys`, `hr app`). Up and Down move through the table while you type.
- **Click** a row to select it. **Connect as** follows the user: SYSDBA for `SYS`, Normal for anyone else; you can change it.
- **Double-click** connects right away with that default.
- **Enter** or **Connect** connects with what **Connect as** shows.
- **Cancel** or Esc closes the dialog.

Connecting replaces PL/SQL Developer's main connection, as its own logon dialog does. The status bar then shows who you are logged on as.

### Refreshing

The table is cached, so the dialog opens without asking 1Password anything. When you add or change items:

- **Refresh database** re-reads the database of the selected row only. Use it after editing a `proxies` field or adding an account for one database.
- **Refresh all** re-reads everything. It makes one 1Password CLI call per own-login item, so with many databases it takes a while; the status line shows progress and the old table stays usable meanwhile.

The first time the dialog opens there is no cache yet, so it reads everything by itself.

## Settings

Optional, in `%APPDATA%\plsqldev-plugins\1password.ini`:

```ini
; the 1Password CLI to run (default: op.exe from the PATH)
op=op.exe
; vaults to list, comma-separated names (default: all vaults)
vaults=Private,Work
; only items with this tag are listed (default: oracle); empty lists every item
tag=oracle
```

The tag filter is applied by 1Password itself, so the plug-in never receives your other items.

## Files

All in `%APPDATA%\plsqldev-plugins\`, none holding a password:

- `1password.ini`: the settings above, if you create it.
- `1password-accounts.json`: the cached table (item titles, usernames, proxy schemas, item and vault ids). Delete it to force a full refresh.

## Security

- Passwords are read from 1Password only when you connect, for the one account you picked, and wiped from the plug-in's memory after the logon. They are never written to disk.
- The plug-in runs the 1Password CLI, which asks the 1Password app for each request. 1Password approves PL/SQL Developer once per instance (Windows Hello), and the approval lapses after 10 minutes without requests or when 1Password locks.
- The cache file holds titles, usernames and schema names, no secrets.
- The plug-in opens no network connection of its own; the logon itself is done by PL/SQL Developer and the Oracle client.

## Troubleshooting

| What you see | Likely cause and fix |
|---|---|
| No **1Password** group on the Plug-Ins tab | Not enabled: **Configure > Plug-Ins**, tick it, restart. Or the DLL is in the PlugIns folder of another installation or of the 32-bit version. |
| "could not start op.exe" | The CLI is not on PL/SQL Developer's PATH. Install it, restart PL/SQL Developer, or set `op=` to its full path in `1password.ini`. |
| The table is empty | No item carries the tag, or the titles do not follow the shapes above, or `vaults=` names the wrong vaults. Fix the items, then **Refresh all**. |
| A new item or proxy is missing | The table is cached: **Refresh database** on a row of that database, or **Refresh all**. |
| 1Password asks for your account password | Windows Hello is not switched on in 1Password (**Settings > Security**). |
| "Logon to ... failed" | The password is wrong, the TNS alias is not in `tnsnames.ora`, or a query is still running in PL/SQL Developer. The Oracle error is shown by PL/SQL Developer. |
| Connecting seems to hang | The Oracle client is retrying: check the TNS entry (for cloud databases, that the wallet directory is set and current), or lower `retry_count` in the entry so failures show quickly. |

## Building from source

See the [repository README](../README.md#building-from-source). The code:

- `naming.rs`: title convention and connect-as rules
- `store.rs`: the `Store` trait a secret backend implements (`list`, `secret`), and a self-wiping `Password`
- `onepassword.rs`: the 1Password backend (the Windows CLI, run without a console window)
- `config.rs`: settings and the account cache
- `rows.rs`: the table rows, their sort order and one-database refresh merging
- `dialog.rs`: the Win32 dialog; `ide.rs`: PL/SQL Developer callbacks; `lib.rs`: the exported plug-in functions

Unit tests run in WSL: `cargo test -p onepassword_plsqldev --target x86_64-unknown-linux-gnu --lib`.
