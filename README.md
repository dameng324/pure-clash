English | [简体中文](README.zh-CN.md)

<div align="center">
  <img src="assets/icons/app.svg" width="88" alt="Pure Clash icon" />
  <h1>Pure Clash</h1>
  <p>A lightweight native Mihomo desktop client built with Rust and Zed GPUI</p>
  <p>
    <a href="https://linux.do" alt="LINUX DO">
      <img src="https://img.shields.io/badge/LINUX-DO-FFB003.svg?logo=data:image/svg%2bxml;base64,DQo8c3ZnIHhtbG5zPSJodHRwOi8vd3d3LnczLm9yZy8yMDAwL3N2ZyIgd2lkdGg9IjEwMCIgaGVpZ2h0PSIxMDAiPjxwYXRoIGQ9Ik00Ni44Mi0uMDU1aDYuMjVxMjMuOTY5IDIuMDYyIDM4IDIxLjQyNmM1LjI1OCA3LjY3NiA4LjIxNSAxNi4xNTYgOC44NzUgMjUuNDV2Ni4yNXEtMi4wNjQgMjMuOTY4LTIxLjQzIDM4LTExLjUxMiA3Ljg4NS0yNS40NDUgOC44NzRoLTYuMjVxLTIzLjk3LTIuMDY0LTM4LjAwNC0yMS40M1EuOTcxIDY3LjA1Ni0uMDU0IDUzLjE4di02LjQ3M0MxLjM2MiAzMC43ODEgOC41MDMgMTguMTQ4IDIxLjM3IDguODE3IDI5LjA0NyAzLjU2MiAzNy41MjcuNjA0IDQ2LjgyMS0uMDU2IiBzdHlsZT0ic3Ryb2tlOm5vbmU7ZmlsbC1ydWxlOmV2ZW5vZGQ7ZmlsbDojZWNlY2VjO2ZpbGwtb3BhY2l0eToxIi8+PHBhdGggZD0iTTQ3LjI2NiAyLjk1N3EyMi41My0uNjUgMzcuNzc3IDE1LjczOGE0OS43IDQ5LjcgMCAwIDEgNi44NjcgMTAuMTU3cS00MS45NjQuMjIyLTgzLjkzIDAgOS43NS0xOC42MTYgMzAuMDI0LTI0LjM4N2E2MSA2MSAwIDAgMSA5LjI2Mi0xLjUwOCIgc3R5bGU9InN0cm9rZTpub25lO2ZpbGwtcnVsZTpldmVub2RkO2ZpbGw6IzE5MTkxOTtmaWxsLW9wYWNpdHk6MSIvPjxwYXRoIGQ9Ik03Ljk4IDcwLjkyNmMyNy45NzctLjAzNSA1NS45NTQgMCA4My45My4xMTNRODMuNDI2IDg3LjQ3MyA2Ni4xMyA5NC4wODZxLTE4LjgxIDYuNTQ0LTM2LjgzMi0xLjg5OC0xNC4yMDMtNy4wOS0yMS4zMTctMjEuMjYyIiBzdHlsZT0ic3Ryb2tlOm5vbmU7ZmlsbC1ydWxlOmV2ZW5vZGQ7ZmlsbDojZjlhZjAwO2ZpbGwtb3BhY2l0eToxIi8+PC9zdmc+" />
    </a>
  </p>
</div>

A clean, fast native desktop client for [Mihomo](https://github.com/MetaCubeX/mihomo), designed for managing subscriptions, proxies, connections, and live traffic with minimal resource usage.

## Preview

| Light theme | Dark theme |
| :---: | :---: |
| ![Overview in light theme](docs/images/overview-light.png) | ![Overview in dark theme](docs/images/overview-dark.png) |
| ![Tray hover card in light theme](docs/images/tray-popover-light.png) | ![Tray hover card in dark theme](docs/images/tray-popover-dark.png) |

## Features

- **Profiles & subscriptions** — Built-in DIRECT default profile, URL subscriptions with scheduled auto-updates, local YAML import, custom ordering, inline editing, and external default-editor modification with one-click validation & apply
- **Proxies & latency testing** — Grouped proxy selection (auto-switching to a side-tab layout when over 3 groups), compact single-row Rule / Global / Direct mode tabs, remembered mode and node choices, and per-node or per-group delay tests
- **Connections & traffic** — Live connection list with search, TCP/UDP filtering, column sorting, per-connection upload/download speeds, toggleable column visibility, pause/resume inspection, close single or all connections, and real-time speed overview
- **Runtime config & directory shortcuts** — Read-only active `runtime.yaml` section in Settings with YAML syntax highlighting, search, and copy, plus one-click directory opening
- **Editable inbound & proxy command copy** — Directly configure listen scope (`127.0.0.1` / LAN), protocol (`Mixed` / `HTTP` / `SOCKS`), and port, choose a LAN interface IP when in LAN mode, and copy terminal proxy commands for PowerShell, CMD, Bash, Fish, and Nushell
- **System proxy & TUN** — Independent system proxy and TUN controls in the titlebar, selectable TUN stacks (`mips`, `mixed`, `system`, `gvisor`), and automatic restoration of original proxy settings
- **Offline Geo databases** — Bundled `GeoSite.dat`, `GeoIP.dat`, and `Country.mmdb` ready offline, with one-click updates in Settings
- **In-app updates** — Automatic update checks, collapsible release notes for newer versions, and in-app download & installation
- **Desktop integration** — System tray (with a live traffic & mode-switch hover card on Windows), launch at login, close to tray, single instance, light/dark themes, and Chinese/English UI
- **Lightweight** — Native Rust/GPUI client typically using under 30 MB of RAM (excluding the Mihomo kernel)

## Support

Officially supported and verified environments: **Windows 10 (x64)**, **Windows 11 (x64)**, and **Linux GNOME (x64)**.

| Platform / Desktop | Status | Packages | Notes |
| --- | --- | --- | --- |
| Windows 10 (x64) | ✅ Supported & tested | NSIS installer / Portable ZIP | Full support, including the tray hover traffic card |
| Windows 11 (x64) | ✅ Supported & tested | NSIS installer / Portable ZIP | Full support, including the tray hover traffic card |
| Linux GNOME (x64) | ✅ Supported & tested | `.deb` / `.rpm` / `AppImage` | Wayland & X11 (tested on Fedora 44); tray requires an AppIndicator extension |
| Other Linux desktops (x64) | 🟡 Partial (untested) | `.deb` / `.rpm` / `AppImage` | System proxy adapted for Cinnamon / KDE Plasma; feedback is welcome |
| macOS | ❌ Not supported | — | Not yet implemented |

### Feature matrix

| Capability | Windows 10 / 11 (x64) | Linux GNOME (x64) |
| --- | --- | --- |
| Core, profiles, proxies, connections & traffic | ✅ | ✅ |
| System proxy & TUN mode | ✅ | ✅ |
| System tray | ✅ With hover traffic card | ✅ SNI (AppIndicator extension required) |
| Launch at login & single instance | ✅ | ✅ |
| In-app updates | ✅ NSIS / Portable ZIP | ✅ AppImage / `.deb` / `.rpm` |

## Download & Install

Download the latest release from [GitHub Releases](https://github.com/dameng324/pure-clash/releases). Every package bundles the Mihomo kernel and offline Geo databases, ready to use out of the box.

- **Windows installer (`*-setup.exe`)** — Per-user installation, no administrator rights required
- **Windows portable (`*-portable.zip`)** — Extract to any writable folder and run `pure-clash.exe`; config and data stay in the same folder
- **Linux (`.deb` / `.rpm`)** — Install with your system package manager
- **Linux (`AppImage`)** — Make executable (`chmod +x`) and run directly

## Development & Contributing

Requires Rust stable (`cargo run` launches directly with the bundled kernel). For packaging commands, architecture, security details, and contribution rules, see:

- [Architecture & Security Design](docs/pure-clash-architecture.md)
- [Contributing Guide](CONTRIBUTING.md)
- [AI Coding Guidelines](AGENTS.md) — vibe-coded issues and PRs are welcome

## Acknowledgments

- [prime-zt/pure-clash](https://github.com/prime-zt/pure-clash) — upstream Pure Clash project
- [Zed](https://github.com/zed-industries/zed) / GPUI — native UI framework
- [Mihomo](https://github.com/MetaCubeX/mihomo) (MetaCubeX) — proxy kernel
- [Clash Verge Rev](https://github.com/clash-verge-rev/clash-verge-rev) — Linux TUN and configuration reference
- [rust-i18n](https://github.com/longbridge/rust-i18n), [ksni](https://github.com/frostwind/ksni), [tray-icon](https://github.com/tauri-apps/tray-icon), and the open-source community

## License

Licensed under [GPL-3.0](LICENSE).

The bundled Mihomo kernel and MetaCubeX rule data are unmodified upstream GPL-3.0 assets distributed alongside their original licenses and notices. Pure Clash is not affiliated with or endorsed by MetaCubeX.
