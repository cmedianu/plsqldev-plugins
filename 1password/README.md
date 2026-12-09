# 1Password plug-in

A plug-in for PL/SQL Developer (64-bit, version 12 and later) that opens Oracle connections with credentials read from 1Password through the Windows 1Password CLI, so database passwords never have to be typed or saved in PL/SQL Developer.

## What it does

The **1Password > Connect...** button on the Plug-Ins ribbon tab opens a dialog listing the 1Password items **tagged `oracle`** (the tag is a setting) and named after this convention:

- `<DB> DB`: your own login on database `<DB>`. A text field **`proxies`** on the item (comma-separated, spaces ignored, e.g. `APP_OWNER, APP_SEC, ETL`) lists the schemas it proxies into; each becomes its own row, with the schema in the **Proxy to** column and `user[APP_OWNER]` as the user.
- `<DB> DB <SCHEMA>`: a schema with its own password; connects directly.

`<DB>` is the TNS alias, so it must be in `tnsnames.ora`. Items should be 1Password **Database** items (Login items still work). Only the username and password are read; server details are not used.

A tagged **Database item** with any other title (e.g. `MYADB Oracle ADB`) holds several accounts: each section with a username is one, shown as `<title> / <section>`, and so is the item's own username unless a section repeats it. A `proxies` field inside a section gives that account proxy rows too. Its database is the item's `alias` field (a TNS alias), or else `server:port/database` (EZConnect).

The table has one row per logon, with the columns **Database**, **User**, **Proxy to** (empty for a direct logon) and **1Password item**, sorted by database, then user, then proxy schema. Type in the search box to filter (every word must match, in any column, e.g. `sales sec`); arrows move through the table.

- **Click** selects a row and sets **Connect as**: SYSDBA for `SYS`, Normal for anyone else.
- **Double-click** connects right away with that default.
- **Enter** or **Connect** connects with whatever **Connect as** shows.

The main connection is replaced, as with the IDE's own logon.

The table's contents (titles, usernames, proxies; never passwords) are cached in `%APPDATA%\plsqldev-plugins\1password-accounts.json`, so opening the dialog makes no 1Password call. Two buttons re-read 1Password in the background, with progress in the status line while the old table stays usable:

- **Refresh database** re-reads only the selected row's database: one `op item list`, then one `op item get` for that database's `<DB> DB` item.
- **Refresh all** re-reads everything: one `op item list` (per configured vault, or one for all vaults) plus one `op item get` per `<DB> DB` item, so it is slow.

Tagged multi-account items are read in either case, since their database is known only once read. With no cache yet, the first opening refreshes everything by itself. A password is read only for the logon you connect with, and wiped from memory after it.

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

The tag filter is applied by 1Password itself, so the plug-in never sees your other items. An item without the tag does not show up.

To add a proxy target, edit the item's `proxies` field in 1Password, select a row of that database and press **Refresh database**.

## Code

- `naming.rs`: title convention, proxy and connect-as rules
- `store.rs`: the `Store` trait a secret backend implements (`list`, `secret`), and a self-wiping `Password`
- `onepassword.rs`: the 1Password backend (the Windows CLI, run without a console window)
- `config.rs`: settings and the account cache
- `rows.rs`: the logon table rows, their sort order and one-database refresh merging
- `dialog.rs`: the Win32 dialog; `ide.rs`: PL/SQL Developer callbacks; `lib.rs`: exports

Unit tests run in WSL: `cargo test -p onepassword_plsqldev --target x86_64-unknown-linux-gnu --lib`.

Build environment and the plug-in interface: see the [repo README](../README.md).

## Usage

```bash
plsqldev.plugin build 1password       # cross-compile the DLL
plsqldev.plugin install 1password     # build and copy as 1Password.dll into every 64-bit install's PlugIns folder (one UAC prompt)
plsqldev.plugin status 1password      # built vs installed, and whether the IDE is running
plsqldev.plugin uninstall 1password   # remove it (UAC prompt)
```

PL/SQL Developer locks loaded plug-ins, so close it before installing. After the first install, check that the plug-in is enabled under Configure > Plug-Ins.

