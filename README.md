# Canard

A native desktop app for Zulip, written in Rust.

[![Built with iced](https://img.shields.io/badge/Built_with-iced-6f9ceb)](https://iced.rs)
[![icedcn](https://img.shields.io/badge/icedcn-18181b)](https://github.com/airstrike/icedcn)

![The channel list on the left and the “Saturday sail” thread to the right of #general](site/public/img/h-canard-2x.webp)

[canard.airstrike.fyi](https://canard.airstrike.fyi)

- Sign in to several Zulip servers at once.
- Read direct messages from all your servers in one inbox.
- Choose a view for each channel or for the whole server. Try Chat, Unrolled, List or Gallery.
- Try Compact Chat for an IRC-like layout with names beside messages and no avatars.
- Open any topic as a thread beside the chat.
- Browse Recent and Feed without marking messages as read. In Recent, see the latest topics first or show only unread ones. In Feed, read messages in order across unmuted channels.
- Press <kbd>Cmd</kbd> <kbd>K</kbd> on macOS or <kbd>Ctrl</kbd> <kbd>K</kbd> on Windows and Linux to jump to a channel or a person.
- Use Back and Forward to revisit conversations.
- Pick a font from your computer or Google Fonts. Set the size and weight for the interface, messages and code separately.
- Try one of Canard’s original themes or choose from 22 classics including Dracula, Nord and Gruvbox. Pick your own colors and choose a separate theme for code.

## Download

[Download Canard](https://canard.airstrike.fyi) for macOS, Windows or Linux.

- **macOS:** You need a Mac with Apple silicon.
- **Windows:** Download the unsigned ZIP for 64-bit Intel or AMD processors.
- **Linux:** Download the AppImage or tar.gz for 64-bit Intel, AMD or ARM processors.

Update from inside the app on macOS or with AppImageUpdate on Linux. On Windows, download the latest version manually.

You can also [get the latest release on GitHub](https://github.com/airstrike/canard/releases/latest) or [build Canard from source](#build-and-run).

## Build and run

Install Rust with [rustup](https://rustup.rs/).

On Ubuntu, install the following packages for development and testing.

```sh
sudo apt-get update
sudo apt-get install gcc libc6-dev libssl-dev pkg-config \
    fonts-noto-color-emoji mesa-vulkan-drivers tzdata
```

Clone the repository and install the Rust nightly from [rust-toolchain.toml](rust-toolchain.toml).

```sh
git clone https://github.com/airstrike/canard.git
cd canard
rustup toolchain install --profile minimal
cargo run -p canard
```

On macOS, you can also build and open `Canard.app`.

```sh
./scripts/build-macos.sh
open target/release/macos/Canard.app
```

## Develop with a local server

You can try Canard with two fictional Zulip communities on your own machine.

Start the fake server in one terminal.

```sh
cargo run -p fake
```

In another terminal, start Canard.

```sh
cargo run -p canard
```

Sign in with either account. Use any password except `wrong`.

| Community | Server | Email |
|---|---|---|
| Tidepool Workshop | `http://127.0.0.1:9991` | `wren@tidepool.test` |
| Allotment Twelve | `http://127.0.0.1:9992` | `wren@allotment.test` |

On macOS, you can keep your test accounts separate from your own.

```sh
cargo build -p canard
mkdir -p /tmp/canard-home
HOME=/tmp/canard-home ./target/debug/canard
```

Restart the fake server for a fresh start in both communities.

See [fake/src/main.rs](fake/src/main.rs) for ways to simulate slow connections, failed uploads and incoming messages.

## Crates

| Crate | Contents |
|---|---|
| [canard](src/) | Desktop app, screens and account management |
| [canard-client](client/) | Zulip API client and event queue |
| [canard-model](model/) | Zulip organizations, users, channels, topics and messages |
| [ui](ui/) | Components, themes, fonts and icons |
| [fake](fake/) | Local Zulip server for development and tests |

## Thanks

Thank you to Héctor Ramón Jiménez for creating [iced](https://iced.rs) and writing code that sings and inspires.

## About

Canard is an independent project. Not made by Zulip.

## License

Canard is experimental software, provided “as is” without warranty of any kind. See the [MIT license](LICENSE).
