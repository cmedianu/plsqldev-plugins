# plsqldev-plugins

Plug-ins for PL/SQL Developer (64-bit, version 12 and later), written in Rust and cross-compiled from WSL. Each plug-in is a crate in its own folder of this Cargo workspace.

| Folder | DLL | What it does |
|---|---|---|
| [1password](1password/README.md) | `1Password.dll` | opens Oracle connections with credentials read from 1Password |

## Build environment

Everything builds in WSL; nothing is needed on the Windows side except PL/SQL Developer itself.

- Rust stable with the `x86_64-pc-windows-msvc` target (`rustup target add x86_64-pc-windows-msvc`)
- `cargo-xwin` (`cargo install cargo-xwin`), which downloads the MSVC CRT and Windows SDK libraries on first use and links with `lld-link`
- `clang-cl` and `lld-link` on the PATH (LLVM)
- direnv: `direnv allow` once, to put `bin/` and cargo on the PATH

The DLLs link the C runtime statically, so the Visual C++ redistributable is not needed.

## Build and install

```bash
plsqldev.plugin                       # help: commands, plug-ins, PL/SQL Developer versions found
plsqldev.plugin install 1password     # build and copy into every 64-bit install's PlugIns folder (one UAC prompt)
plsqldev.plugin status                # built vs installed per version, and whether the IDE is running
```

PL/SQL Developer locks loaded plug-ins, so close it before installing. After the first install, check that the plug-in is enabled under Configure > Plug-Ins.

## Plug-in interface

The interface is documented in `PlugInDoc\plugindoc.pdf` in the PL/SQL Developer install folder, with C++ and Delphi headers in `PlugInDoc\Interface`. In short:

- The DLL exports plain C functions. Only `IdentifyPlugIn` is required; `CreateMenuItem`, `OnMenuClick`, `RegisterCallback` and `About` are optional.
- Strings are single-byte, zero-terminated and owned by the plug-in.
- The IDE hands the plug-in its functions one by one through `RegisterCallback(index, address)`; the index numbers are listed in `PlugInIntf.pas`.
- Since version 12, menu items are given as `GROUP=...`, `ITEM=...`, `LARGEITEM=...` lines for the ribbon.
- Connection calls: `IDE_SetConnection` (70), `IDE_SetConnectionAs` (98), `IDE_AddConnection` (242), `IDE_ConnectConnection` (243).
