# plsqldev-plugins

Plug-ins for [PL/SQL Developer](https://www.allroundautomations.com/products/pl-sql-developer/) (64-bit, version 12 and later), written in Rust.

| Plug-in | File | What it does |
|---|---|---|
| [1Password](1password/README.md) | `1Password.dll` | log on to Oracle with credentials kept in 1Password |
| [Connection banner](banner/README.md) | `ProdBanner.dll` | show a banner naming the database and user of the connection in use, red on production, green on development |

## Installing a release

Each release carries the compiled plug-in DLLs and a `SHA256SUMS` file. Copy a DLL into the `PlugIns` folder of your PL/SQL Developer installation (e.g. `C:\Program Files\PLSQL Developer 17\PlugIns\`) while PL/SQL Developer is closed, then start it. Each plug-in's README lists what it needs and how to set it up: start with [1Password](1password/README.md).

The DLLs are 64-bit and link the C runtime statically, so no Visual C++ redistributable is needed. They do not work with the 32-bit PL/SQL Developer.

## Building from source

The plug-ins are cross-compiled for Windows from Linux (developed under WSL); nothing is needed on the Windows side except PL/SQL Developer itself.

- Rust stable with the `x86_64-pc-windows-msvc` target: `rustup target add x86_64-pc-windows-msvc`
- [`cargo-xwin`](https://github.com/rust-cross/cargo-xwin): `cargo install cargo-xwin`. It downloads the MSVC C runtime and Windows SDK libraries on first use (accepting Microsoft's licence for them) and links with `lld-link`.
- LLVM's `clang-cl` and `lld-link` on the PATH
- Optional: [direnv](https://direnv.net/), then `direnv allow` once to put `bin/` and cargo on the PATH

```bash
cargo xwin build --release -p onepassword_plsqldev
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
plsqldev.plugin install 1password     # build and install (PL/SQL Developer must be closed)
plsqldev.plugin status                # built vs installed per version, and whether the IDE is running
plsqldev.plugin uninstall 1password   # remove it
```

PL/SQL Developer locks loaded plug-ins, so close it before installing.

### Connection banner

`plsqldev.plugin install banner` builds and installs `ProdBanner.dll`. It has no button: list your databases by environment in `%APPDATA%\plsqldev-plugins\banner.ini` (`production=SALES,HR`, `development=*DEV`) and the title bar shows the database and user of the active window's connection, red on production, green on development. Details and the other settings are in the [banner README](banner/README.md).

### Making a release

1. Set the version in the plug-in's `Cargo.toml` and commit.
2. Build the release files from that clean commit: `plsqldev.plugin release 1password`. It writes `dist/1Password.dll` and `dist/SHA256SUMS`, and builds with `--remap-path-prefix` so no local directory (home, checkout, cargo registry) ends up in the DLL's error-location strings; it stops if one still does.
3. Tag the commit (`git tag -a v1.0.0 -m "v1.0.0"`), push the tag, and attach the files in `dist/` to the release for that tag (e.g. `gh release create v1.0.0 dist/*`).

## Writing a plug-in

The interface is documented in `PlugInDoc\plugindoc.pdf` in the PL/SQL Developer install folder, with C++ and Delphi headers in `PlugInDoc\Interface`. In short:

- The DLL exports plain C functions. Only `IdentifyPlugIn` is required; `CreateMenuItem`, `OnMenuClick`, `RegisterCallback` and `About` are optional.
- Strings are single-byte, zero-terminated and owned by the plug-in; they must stay valid after the call returns.
- The IDE hands the plug-in its functions one by one through `RegisterCallback(index, address)`; the index numbers are listed in `PlugInIntf.pas`.
- Since version 12, menu items are given as `GROUP=...`, `ITEM=...`, `LARGEITEM=...` lines for the ribbon.
- Connection calls: `IDE_SetConnection` (70), `IDE_SetConnectionAs` (98), `IDE_AddConnection` (242), `IDE_ConnectConnection` (243).
- Reading connections: `IDE_GetConnectionInfo` (12) for the main one, `IDE_GetWindowConnection` (245) for the active window's index into the list that `IDE_GetConnectionInfoEx` (240) walks. The IDE reports changes through the optional exports `OnConnectionChange`, `OnWindowChange` and `OnWindowConnectionChange`.

A 32-bit and a 64-bit PL/SQL Developer each need a plug-in built for them; these are built for 64-bit only.

## Licence

MIT, see [LICENSE](LICENSE). PL/SQL Developer is a product of Allround Automations; 1Password is a trademark of AgileBits Inc. This project is not affiliated with either.
