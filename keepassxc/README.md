# KeePassXC plug-in for PL/SQL Developer

Log on to Oracle from PL/SQL Developer with credentials kept in [KeePassXC](https://keepassxc.org/). A **KeePassXC** button lists your database accounts from the running KeePassXC; pick one and the plug-in reads its password from KeePassXC and logs you on. Passwords are never typed, never saved in PL/SQL Developer and never written to disk by the plug-in.

- One row per way to log on: each account, plus one row per schema it proxies into (`scott[APP_OWNER]`).
- Search across database, user, proxy schema and entry title; Enter or a double-click connects.
- `SYS` logs on as SYSDBA by default.
- Listing is one quick request to KeePassXC, so **Refresh** takes a fraction of a second.
- Works while your database is unlocked in KeePassXC; you approve the plug-in once, and KeePassXC asks once per entry before releasing its password.

It talks to KeePassXC the way the KeePassXC-Browser extension does: through `keepassxc-proxy`, with an encrypted protocol and an association you approve in KeePassXC.

## How your entries must look

The plug-in lists every entry, in any group of the open database (except the Recycle Bin), whose **URL** is an `oracle://` URL:

```text
oracle://<user>@<DB>
oracle://<user>@<DB>?proxies=<SCHEMA>,<SCHEMA>,...
```

| Field | What the plug-in does with it |
|---|---|
| **URL** | Required. `<DB>` is what PL/SQL Developer connects to: a TNS alias from `tnsnames.ora` (recommended), or Easy Connect `host:port/service`. `<user>` is the account. `proxies` (optional) lists schemas this account proxies into, comma-separated; spaces and empty entries are ignored. Percent-encode special characters in the user (`@` as `%40`). |
| **Password** | Required. Read only when you connect. |
| **Username** | Used to log on; if empty, the user from the URL is used. |
| **Title** | Free text, shown in the table's last column and searched. A clear convention is `<DB> DB <USER>`, e.g. `SALES DB SYS`. |
| **Group** | Any; the plug-in does not look at groups. |

Examples:

| Title | Username | URL | Rows in the table |
|---|---|---|---|
| `SALES DB` | `scott` | `oracle://scott@SALES?proxies=APP_OWNER,APP_SEC` | `scott`, `scott[APP_OWNER]`, `scott[APP_SEC]` |
| `SALES DB SYS` | `SYS` | `oracle://SYS@SALES` | `SYS` (connects as SYSDBA by default) |
| `HR reporting` | `rpt` | `oracle://rpt@hrdb.example.com:1521/HRPDB` | `rpt` |

Entries with other URLs (websites, nothing) are ignored, so Oracle accounts can live in the same database as everything else. A proxy row logs on as `user[SCHEMA]`, which needs the grant `ALTER USER <SCHEMA> GRANT CONNECT THROUGH <user>` in the database. `SYS` never gets proxy rows. Expired entries are withheld by KeePassXC unless its browser integration allows expired credentials.

To move existing accounts from 1Password into this shape, see [Importing from 1Password](#importing-from-1password).

## Requirements

- **PL/SQL Developer 12 or later, 64-bit**, on Windows.
- **KeePassXC** (tested with 2.8.0), running, with the database unlocked when you connect. In **Tools > Settings > Browser Integration**:
  - **General:** tick **Enable browser integration** (no browser needs to be ticked).
  - **Advanced:** tick **Allow limited access to all entries in connected databases (ignores site access restrictions)**. Without it KeePassXC refuses to list entries.
  - Leave **Never ask before accessing credentials** off, so KeePassXC still asks per entry.
- An **Oracle client** that PL/SQL Developer already uses, with the databases you name in `tnsnames.ora` (unless you use Easy Connect).

## Install

1. Download `KeePassXC.dll` from the release (and `SHA256SUMS`, to check it: `certutil -hashfile KeePassXC.dll SHA256` in a Command Prompt should print the same hash).
2. Close PL/SQL Developer.
3. Copy `KeePassXC.dll` into the `PlugIns` folder of your installation, e.g. `C:\Program Files\PLSQL Developer 17\PlugIns\`. Windows asks for administrator rights, as for any change under Program Files.
4. Start PL/SQL Developer. A **KeePassXC** button appears in the **Logon** group of the **Plug-Ins** ribbon tab. If it does not, tick **KeePassXC connections** under **Configure > Plug-Ins** and restart.

To uninstall, close PL/SQL Developer and delete `KeePassXC.dll` from the `PlugIns` folder; revoke its access in KeePassXC (see [Security](#security)).

## Using it

Click **KeePassXC** on the Plug-Ins tab.

1. **The first time** (and for each other KeePassXC database you use it with), KeePassXC shows **New key association request**: give the connection a name, e.g. `plsqldev`, and click **Save and allow access**.
2. The table lists one row per logon, with the columns **Database**, **User**, **Proxy to** (empty for a direct logon) and **1Password item** (the entry title), sorted by database, user and proxy schema.
3. Type in the search box to filter: a row stays when every word appears in one of its columns (`sales sys`, `hr app`). Up and Down move through the table while you type.
4. **Click** a row to select it; **Connect as** follows the user: SYSDBA for `SYS`, Normal for anyone else. **Double-click** connects with that default; **Enter** or **Connect** uses what **Connect as** shows.
5. **The first connect with each entry** makes KeePassXC ask to allow access to it: tick **Remember** and click **Allow Selected**.

Connecting replaces PL/SQL Developer's main connection, as its own logon dialog does. The table is cached, so the dialog opens instantly; press **Refresh** after adding or changing entries.

## Settings

Optional, in `%APPDATA%\plsqldev-plugins\keepassxc.ini`:

```ini
; keepassxc-proxy.exe to start (default: found next to a standard or scoop install, else on the PATH)
proxy=C:\Program Files\KeePassXC\keepassxc-proxy.exe
```

## Files

All in `%APPDATA%\plsqldev-plugins\`:

- `keepassxc-accounts.json`: the cached table (entry titles, users, databases, proxy schemas and entry ids). No passwords. Delete it to force a refresh.
- `keepassxc-association.dat`: the association key KeePassXC approved, encrypted with Windows DPAPI so only your Windows account on this machine can read it.
- `keepassxc.ini`: the settings above, if you create it.

## Security

- The plug-in reads a password only when you connect, for the entry you picked, after KeePassXC allows it; it is wiped from the plug-in's memory after the logon and never written to disk.
- KeePassXC releases nothing while the database is locked; a locked database makes the plug-in bring up KeePassXC's unlock window and ask you to retry.
- The association lets the plug-in list entries and request passwords while the database is unlocked. Revoke it in KeePassXC under **Database > Database Settings > Browser Integration**.
- Listing returns titles, URLs and ids only; no passwords.

## Troubleshooting

| What you see | Likely cause and fix |
|---|---|
| "Could not reach KeePassXC … Is it running, with browser integration enabled?" | Start KeePassXC, enable browser integration, or set `proxy=` in `keepassxc.ini`. |
| "KeePassXC's database is locked" | Unlock it in KeePassXC (its unlock window comes forward), then try again. |
| "KeePassXC does not allow listing entries" | Tick **Allow limited access to all entries…** under Browser Integration > Advanced. |
| The table is empty | No entry has an `oracle://` URL, or they are in another database than the one open; fix the URLs, then **Refresh**. |
| An entry is missing | Its URL is not an `oracle://` URL, it is in the Recycle Bin, or the table is cached: **Refresh**. |
| "KeePassXC returned no entry (denied, or no such uuid)" | You denied access to it (or it was deleted since the last refresh). Clear the decision in KeePassXC's database settings, or **Refresh**. |
| "Logon to … failed" | Wrong password, the alias is not in `tnsnames.ora`, or a query is still running. PL/SQL Developer shows the Oracle error. |

## Importing from 1Password

`bin/plsqldev.keepassxc.import-1password` (in this repository, run from WSL or Linux with `uv`) copies the accounts of the [1Password plug-in](../1password/README.md#how-your-items-must-look) into KeePassXC in the shape above: one entry per account in `Oracle/<DB>` (or a personal group for your own usernames), with the `oracle://` URL built from the 1Password item. It reads 1Password with `op.exe` and writes with `keepassxc-cli`.

```bash
# plan only: asks the KeePassXC master password, reads 1Password, prints add / move / update (no passwords)
plsqldev.keepassxc.import-1password --db 'C:\path\to\db.kdbx' --key-file 'C:\path\to\db.key' --personal-user scott --personal-group _ME

# close the database in KeePassXC (Database > Close), then write
plsqldev.keepassxc.import-1password --db 'C:\path\to\db.kdbx' --key-file 'C:\path\to\db.key' --personal-user scott --personal-group _ME --apply

# file every oracle:// entry already under Oracle into Oracle/<DB> by its URL, without reading 1Password
plsqldev.keepassxc.import-1password --sort --db 'C:\path\to\db.kdbx' --key-file 'C:\path\to\db.key' --apply
```

Entries are matched by title anywhere under the group; nothing is deleted. `--only <DB>` limits it to some databases. The script refuses to write while KeePassXC has a database unlocked: close it in KeePassXC first (locking is not enough, as KeePassXC may keep and later save its in-memory copy), and reopen it afterwards.

## Building from source

See the [repository README](../README.md#building-from-source). The code:

- `src/protocol.rs`: the KeePassXC browser protocol over `keepassxc-proxy` (NaCl box, native-messaging framing)
- `src/backend.rs`: the secret store: entries to accounts, passwords on connect, error advice
- `src/url.rs`: the `oracle://` URL
- `src/association.rs`: the stored association (DPAPI)
- `examples/probe.rs`: a command-line probe for the protocol (`associate`, `list`, `get <uuid>`)
