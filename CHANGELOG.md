# Changelog

All plug-ins in this repository are released together under one version. The format follows [Keep a Changelog](https://keepachangelog.com/).

## 1.1.0 (2026-12-10)

### Added

- **KeePassXC plug-in** (`KeePassXC.dll`): log on with credentials from the running KeePassXC through its browser-integration channel. Lists every entry with an `oracle://<user>@<DB>?proxies=...` URL in one quick request, reads a password only on connect (KeePassXC asks once per entry), keeps its association DPAPI-encrypted.
- **Connection banner** (`ProdBanner.dll`): a banner on the title bar naming the database and user of the active window's connection, coloured by environment from `banner.ini`.
- `bin/plsqldev.keepassxc.import-1password`: copy the 1Password plug-in's accounts into KeePassXC, filed in `Oracle/<DB>` and a personal group, or sort existing `oracle://` entries by their URL (`--sort`). Dry run by default; refuses to write while KeePassXC has a database unlocked.
- Each logon plug-in has its own ribbon button and SVG icon in a shared **Logon** group.
- `plsqldev.plugin release all` builds every plug-in into `dist/` with one `SHA256SUMS`.

### Changed

- The logon dialog, table, cache and PL/SQL Developer calls moved into the shared `plsqldev_core` crate; a password manager is a `Store` implementation plus `export_plugin!`.
- The KeePassXC dialog has a single **Refresh** button; 1Password keeps **Refresh database** and **Refresh all**, as its full refresh is slow.

### Fixed

- **Refresh database** could end PL/SQL Developer: the account list was emptied while the selected row still pointed into it. Panics in the dialog's window procedure and worker threads are now caught; the dialog reports the error and the IDE keeps running.

## 1.0.0 (2026-12-09)

### Added

- **1Password plug-in** (`1Password.dll`): log on with credentials from 1Password through the Windows 1Password CLI. Items tagged `oracle` titled `<DB> DB` or `<DB> DB <SCHEMA>`, or Database items with one section per account; proxy logons from a `proxies` field; one table row per logon, sorted and searchable; SYSDBA by default for `SYS`; cached account list with per-database refresh.
