# Zalo Swift

**English** · **[Tiếng Việt](README.vi.md)**

A Zalo client for macOS, built in SwiftUI on top of a protocol engine written in Rust. Light, fast, and at home on the Mac.

[![Platform](https://img.shields.io/badge/platform-macOS%2015%2B-blue.svg)](https://github.com/vuluonganh/zalo-swift/releases)
[![Rust](https://img.shields.io/badge/rust-stable-orange.svg)](https://www.rust-lang.org/)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

> [!NOTE]
> An independent, non-commercial project for learning and protocol-interoperability research. It is **not** affiliated with, endorsed by, or sponsored by VNG Corporation or Zalo. "Zalo" is used only to describe the service the app connects to. Use it at your own risk.

---

## Overview

`Zalo Swift` has two parts:

- **The app** — a native SwiftUI app for macOS ([`native/macos/chat-prototype/`](native/macos/chat-prototype)) that uses the system font, system colours, light and dark mode, and the platform's conventions.
- **The protocol engine** — a Rust library ([`src/`](src)) that handles sign-in, encryption, the WebSocket connection, storage, sync and calls. The SwiftUI app talks to it through a bridge process ([`src/gui/swift_bridge.rs`](src/gui/swift_bridge.rs)) using lines of JSON.

```
SwiftUI app  ──JSON over stdin/stdout──▶  Rust bridge  ──▶  protocol engine  ──▶  Zalo servers
```

## Features

**Messaging**
- Sign in with a QR code; the session is kept on your Mac.
- One-to-one chats, groups and My Cloud; replies, forwarding, reactions, pinning and recall.
- Send text, photos (paste straight from the clipboard and preview before sending), files and stickers; link previews.
- `Return` sends and `Shift+Return` adds a new line; nothing is sent while a Vietnamese input method (Telex, VNI) is still composing a word.
- The chat list shows recent conversations, and older messages load as you scroll up.

**Voice & video calls**
- One-to-one voice and video calls, with a compact call bar that follows you between conversations.
- Call records appear as cards in the conversation, with a call-back button.
- VoiceOver announces call state changes.

**Sync**
- Pull your message history from your phone (approve on the phone, then receive the encrypted data).

**Interface**
- Colours from Apple's system palette, with light and dark mode and your macOS accent colour.
- Six colour themes, including **Neutral** (shades of black).
- Six app icons to choose from in Settings, plus an automatic one that follows light and dark mode.
- Motion respects the system's *Reduce motion* setting.

A detailed table of what works and what's still limited: [docs/TINH_NANG.md](docs/TINH_NANG.md) (Vietnamese).

## Install

Download the `.dmg` from [GitHub Releases](https://github.com/vuluonganh/zalo-swift/releases), open it and drag `Zalo Swift.app` into `/Applications`. Full guide: [docs/CAI_DAT.md](docs/CAI_DAT.md) (Vietnamese).

## Build from source

Requirements:
- macOS 15 or later
- Rust stable ([rustup.rs](https://rustup.rs/))
- Xcode Command Line Tools and CMake (to build `libopus` and `sqlite3` statically)
- FFmpeg (optional, only needed for video calls)

```bash
xcode-select --install
brew install cmake ffmpeg
git clone https://github.com/vuluonganh/zalo-swift.git zalo-swift
cd zalo-swift
sh native/macos/chat-prototype/build.sh
open "target/Zalo Swift.app"
```

The build script compiles the Rust engine and the SwiftUI app, bundles the icons, and ad-hoc signs the result as `target/Zalo Swift.app`.

> If CMake 4.0+ reports a minimum-version error in `opus-sys`, set `CMAKE_POLICY_VERSION_MINIMUM=3.5` (the build script already sets it).

### Demo mode

Run with sample data and no account — handy for trying the interface:

```bash
open -n "target/Zalo Swift.app" --args --demo --data /tmp/zalo-demo
```

Add `--demo-call=voice|video|voice-elsewhere|video-elsewhere|incoming` to start with a simulated call.

## Data & security

- Messages, your session and caches are stored **only on your Mac**. The app connects only to Zalo's servers.
- `session.json` holds the `zpw_sek` cookie, the `zpw_enk` key and the device identifier — **never** share or commit it. Local data files are already in `.gitignore`.
- Turn on FileVault if you share your Mac.

## Documentation

The docs are in Vietnamese:

- [Install](docs/CAI_DAT.md) · [User guide](docs/HUONG_DAN_SU_DUNG.md) · [Features & limits](docs/TINH_NANG.md) · [Troubleshooting](docs/KHAC_PHUC_SU_CO.md)
- [Architecture](docs/KIEN_TRUC_HE_THONG.md) · [Zalo protocol notes](docs/GIAO_THUC_ZALO.md)
- Notes on the SwiftUI app: [native/macos/chat-prototype/README.md](native/macos/chat-prototype/README.md)

## Credits

The protocol engine — sign-in, parameter encryption, the WebSocket connection, storage, history sync and calls — comes from **[ctdozlite](https://github.com/ctdoteam1110/ctdozlite)** by **ctdoteam1110**, built by **TIPC1110** and **Đỗ Trung Thành ([@thanhdo1110](https://github.com/thanhdo1110))** with its contributors. Thanks to them for researching Zalo's protocol and rewriting it in Rust. `Zalo Swift` builds its macOS app on that foundation.

The original copyright notices are kept in [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE), as those licences require.

### Static analysis & third-party material

- To understand Zalo's packet format and request signing, the protocol engine relies on **static analysis** of Zalo's public installers (notes in `re-notes/`). The findings are used only for an independent rewrite; no Zalo machine code or original assets are redistributed in releases.
- The sticker set in `src/assets/ami_fat_cat/` is a third-party artist's work, used only to test the interface.

Any of this material will be removed as soon as its owner asks — please open a [GitHub issue](https://github.com/vuluonganh/zalo-swift/issues).

## License

Dual-licensed under **[MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE)**.
