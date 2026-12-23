# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Hover over a reaction to see who reacted.
- If more than three people reacted, open the Reactions dialog from there to see everyone grouped by emoji.

### Fixed

- Custom emoji in reactions were tiny if the picture was wide or tall. They’re now larger and have the same proportions as the original picture.
- In the line above a reply, you now see the text of each link in the link color instead of raw Markdown.
- When two people had the same name, you could see the wrong profile picture and name color in the line above a reply.
- You can now click the line above a reply to go to the original message. Before, nothing happened when you clicked it.
- You can now dismiss the “New” line in a conversation by pressing Esc or sending a message.

## [0.1.0] - 2026-12-23

First public release.

### Added

- Sign in to several Zulip servers at once and read all your direct messages in one inbox.
- Choose Chat, Unrolled, List or Gallery for each channel or for the whole server.
- Open any topic as a thread beside the chat.
- Press <kbd>Cmd</kbd> <kbd>K</kbd> to jump to a channel or a person.
- Pick your own colors and choose a separate theme for code.
- Download Canard for macOS on Apple silicon, Windows or Linux. You can get automatic updates on macOS only.

[unreleased]: https://github.com/airstrike/canard/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/airstrike/canard/releases/tag/v0.1.0
