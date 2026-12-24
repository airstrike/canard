# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.1] - 2026-12-23

### Added

- Hover over a reaction to see who reacted.
- If more than three people reacted, open the Reactions dialog from there to see everyone grouped by emoji.
- When you open Canard, the window is the same size and in the same place as when you last used it. On Linux with Wayland, only the size is the same.
- On Linux and Windows, you now see an icon beside the settings button when a new version is available. Click it to open the download page.
- You can now choose Tokyo Night Ultra and Tokyo City in Classic themes and in the Code Theme list.

### Changed

- On macOS, you now choose when to download a new version. Click the icon beside the settings button once to download the new version and restart Canard. You can see how much you’ve downloaded in the ring around the icon.
- The setting for automatic downloads is now called “Notify me about new versions”.
- You can now use gradients with any built-in theme. They’re on by default. For flat colors, turn off “Gradient” in Appearance.
- In Paper Light, you now see keywords such as `pub fn` in warm gray instead of purple. Only macros are purple.
- In Rust code blocks, you can now tell function calls like `HashMap::new` and macros apart from other names by color. In the Paper and icedcn themes, `self` is now red.

### Fixed

- Custom emoji in reactions were tiny if the picture was wide or tall. They’re now larger and have the same proportions as the original picture.
- In the line above a reply, you now see the text of each link in the link color instead of raw Markdown.
- When two people had the same name, you could see the wrong profile picture and name color in the line above a reply.
- You can now click the line above a reply to go to the original message. Before, nothing happened when you clicked it.
- You can now dismiss the “New” line in a conversation by pressing Esc or sending a message.
- In Classic themes and the Code Theme list, you now see code in the colors each theme’s authors chose. In Dracula, for example, keywords are pink and strings are yellow.
- In code blocks, you now see `//` in the same color as the rest of the comment.

## [0.1.0] - 2026-12-23

First public release.

### Added

- Sign in to several Zulip servers at once and read all your direct messages in one inbox.
- Choose Chat, Unrolled, List or Gallery for each channel or for the whole server.
- Open any topic as a thread beside the chat.
- Press <kbd>Cmd</kbd> <kbd>K</kbd> to jump to a channel or a person.
- Pick your own colors and choose a separate theme for code.
- Download Canard for macOS on Apple silicon, Windows or Linux. You can get automatic updates on macOS only.

[unreleased]: https://github.com/airstrike/canard/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/airstrike/canard/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/airstrike/canard/releases/tag/v0.1.0
