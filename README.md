# plsqldev-plugins

Plug-ins for [PL/SQL Developer](https://www.allroundautomations.com/products/pl-sql-developer/) (64-bit, version 12 and later) that keep database passwords in a password manager and make it obvious which database you are working on. Written in Rust, MIT licensed.

| Plug-in | File | What it does |
|---|---|---|
| [1Password](1password/README.md) | `1Password.dll` | Log on to Oracle with credentials kept in 1Password |
| [KeePassXC](keepassxc/README.md) | `KeePassXC.dll` | Log on to Oracle with credentials kept in KeePassXC |
| [Connection banner](banner/README.md) | `ProdBanner.dll` | Show a banner naming the database and user of the connection in use, coloured by environment (red on production) |

The two logon plug-ins share one dialog: a searchable table with one row per way to log on (each account, plus one row per schema it proxies into), **Connect as** defaulting to SYSDBA for `SYS`, and a cached list so it opens instantly. Passwords are read from the password manager only when you connect, wiped from memory after the logon, and never written to disk or saved in PL/SQL Developer.

## How your password manager entries must look

The logon plug-ins only list entries in a known shape. In short:

| | 1Password | KeePassXC |
|---|---|---|
| **Which entries** | Items tagged `oracle` (configurable), category Database or Login | Entries whose URL starts with `oracle://`, in any group |
| **Database** | From the title: `<DB> DB` or `<DB> DB <SCHEMA>`, `<DB>` being the TNS alias | From the URL: `oracle://<user>@<DB>` |
| **User** | The item's `username` field | The entry's username, else the user in the URL |
| **Password** | The item's `password` field | The entry's password |
| **Proxy schemas** | Text field `proxies`: `APP_OWNER, APP_SEC` | In the URL: `?proxies=APP_OWNER,APP_SEC` |
| **Several accounts in one entry** | Database item with one section per account, database from its `alias` field | One entry per account |
| **Example** | Title `SALES DB SYS`, username `SYS` | URL `oracle://SYS@SALES`, title `SALES DB SYS` |

The full rules, with examples, are in each plug-in's README: [1Password](1password/README.md#how-your-items-must-look), [KeePassXC](keepassxc/README.md#how-your-entries-must-look).

## Installing a release

Download the DLLs you want and `SHA256SUMS` from the [latest release](../../releases/latest). Check a download in a Command Prompt with `certutil -hashfile 1Password.dll SHA256`, then:

1. Close PL/SQL Developer.
2. Copy the DLL into the `PlugIns` folder of your installation, e.g. `C:\Program Files\PLSQL Developer 17\PlugIns\` (Windows asks for administrator rights).
3. Start PL/SQL Developer. The logon plug-ins add a button to the **Logon** group of the **Plug-Ins** ribbon tab; the banner has no button. Each can be switched off under **Configure > Plug-Ins**.

Each plug-in's README lists its requirements and settings. The DLLs are 64-bit and link the C runtime statically, so no Visual C++ redistributable is needed; they do not work with the 32-bit PL/SQL Developer. Settings and caches live in `%APPDATA%\plsqldev-plugins\`; none of them holds a password.

## Scripts

| Script | What it does |
|---|---|
| `bin/plsqldev.plugin` | Build, install, uninstall and release the plug-ins from WSL (see below). |
| `bin/plsqldev.keepassxc.import-1password` | Copy the 1Password plug-in's accounts into KeePassXC in the KeePassXC plug-in's shape, or file existing `oracle://` entries into per-database groups (`--sort`). Dry run unless `--apply`. See the [KeePassXC README](keepassxc/README.md#importing-from-1password). |

The Python scripts run with [uv](https://docs.astral.sh/uv/); run with no arguments, each prints its help and changes nothing.

## Building from source

The plug-ins are cross-compiled for Windows from Linux (developed under WSL); nothing is needed on the Windows side except PL/SQL Developer itself.

- Rust stable with the `x86_64-pc-windows-msvc` target: `rustup target add x86_64-pc-windows-msvc`
- [`cargo-xwin`](https://github.com/rust-cross/cargo-xwin): `cargo install cargo-xwin`. It downloads the MSVC C runtime and Windows SDK libraries on first use (accepting Microsoft's licence for them) and links with `lld-link`.
- LLVM's `clang-cl` and `lld-link` on the PATH
- Optional: [direnv](https://direnv.net/), then `direnv allow` once to put `bin/` and cargo on the PATH

```bash
cargo xwin build --release -p onepassword_plsqldev   # or keepassxc_plsqldev, banner_plsqldev
# result: target/x86_64-pc-windows-msvc/release/onepassword_plsqldev.dll (install it as 1Password.dll)
```

Unit tests run natively on Linux:

```bash
cargo test --workspace --target x86_64-unknown-linux-gnu --lib
```

### Build and install from WSL

`bin/plsqldev.plugin` builds a plug-in and copies it into every 64-bit PL/SQL Developer under `C:\Program Files` with one UAC prompt:

```bash
plsqldev.plugin                       # help: commands, plug-ins, PL/SQL Developer versions found
plsqldev.plugin install keepassxc     # build and install (PL/SQL Developer must be closed)
plsqldev.plugin status                # built vs installed per version, and whether the IDE is running
plsqldev.plugin uninstall keepassxc   # remove it
```

The plug-in names are `1password`, `keepassxc` and `banner`. PL/SQL Developer locks loaded plug-ins, so close it before installing.

### Repository layout

| Folder | Crate | Contents |
|---|---|---|
| `core/` | `plsqldev_core` | Shared by the plug-ins: the logon dialog and its table, the account cache and settings files, title and proxy rules, the `Store` trait a secret backend implements, and the calls into PL/SQL Developer. `export_plugin!` generates a logon plug-in's DLL exports. |
| `1password/` | `onepassword_plsqldev` | The 1Password backend (runs the Windows 1Password CLI). |
| `keepassxc/` | `keepassxc_plsqldev` | The KeePassXC backend (browser-integration protocol through `keepassxc-proxy`). |
| `banner/` | `banner_plsqldev` | The connection banner. |
| `bin/` | | The scripts above. |

A new password manager needs a crate with a `Store` implementation (`list` and `secret`), a `Plugin` description and one `export_plugin!` line; see `core/src/lib.rs`.

### Making a release

1. Set the version in the plug-ins' `Cargo.toml` files, add a [CHANGELOG](CHANGELOG.md) entry, and commit.
2. Build the release files from that clean commit: `plsqldev.plugin release all`. It writes every DLL and one `SHA256SUMS` to `dist/`, building with `--remap-path-prefix` so no local directory (home, checkout, cargo registry) ends up in the DLLs' error-location strings; it stops if one still does.
3. Tag the commit (`git tag -a v1.1.0 -m "v1.1.0"`), push the tag, and attach the files in `dist/` to the release for that tag (`gh release create v1.1.0 dist/*`).

## Writing a plug-in

The interface is documented in `PlugInDoc\plugindoc.pdf` in the PL/SQL Developer install folder, with C++ and Delphi headers in `PlugInDoc\Interface`. In short:

- The DLL exports plain C functions. Only `IdentifyPlugIn` is required; `CreateMenuItem`, `OnMenuClick`, `RegisterCallback`, `OnActivate` and `About` are optional.
- Strings are single-byte, zero-terminated and owned by the plug-in; they must stay valid after the call returns.
- The IDE hands the plug-in its functions one by one through `RegisterCallback(index, address)`; the index numbers are listed in `PlugInIntf.pas`.
- Since version 12, menu items are given as `GROUP=...`, `ITEM=...`, `LARGEITEM=...` lines for the ribbon. Since version 15 a plug-in can register SVG icons (`IDE_RegisterSVG`, 270) and attach them to its items (`IDE_CreateToolButton`, 150); the colour `#434A54` follows the IDE theme.
- Connection calls: `IDE_SetConnection` (70), `IDE_SetConnectionAs` (98), `IDE_AddConnection` (242), `IDE_ConnectConnection` (243).
- Reading connections: `IDE_GetConnectionInfo` (12) for the main one, `IDE_GetWindowConnection` (245) for the active window's index into the list that `IDE_GetConnectionInfoEx` (240) walks. The IDE reports changes through the optional exports `OnConnectionChange`, `OnWindowChange` and `OnWindowConnectionChange`.
- A panic must never unwind into PL/SQL Developer: it ends the IDE without a crash report. Catch it in every exported function and window procedure.

A 32-bit and a 64-bit PL/SQL Developer each need a plug-in built for them; these are built for 64-bit only.

## Contributing

Issues and pull requests are welcome. Please keep the tests passing (`cargo test --workspace --target x86_64-unknown-linux-gnu --lib`), keep pure logic (parsing, matching, formatting) in testable functions apart from the Windows code, and use [Conventional Commits](https://www.conventionalcommits.org/) (`feat(keepassxc): ...`, `fix(core): ...`). Never put real database, user or host names in code, tests or docs: use made-up ones like `SALES`, `HR` and `scott`.

## Licence

MIT, see [LICENSE](LICENSE). PL/SQL Developer is a product of Allround Automations; 1Password is a trademark of AgileBits Inc.; KeePassXC is a project of the KeePassXC Team. This project is not affiliated with any of them.
