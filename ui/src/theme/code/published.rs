//! The code colors of well-known themes, copied from the files of their
//! authors.

use icedcn::Color;

use super::{Kind, rgb};
use crate::theme::scheme::Mode;

/// The code colors of a well-known editor theme, as its authors published them.
#[derive(Debug, PartialEq)]
pub struct Published {
    /// Identifies the theme in the saved settings.
    pub id: &'static str,
    pub name: &'static str,
    pub mode: Mode,
    pub(super) background: u32,
    pub(super) text: u32,
    /// One color per part, in the order of [`Part`](super::Part), without the
    /// background.
    pub(super) colors: [u32; 6],
    /// The kinds whose color differs from that of the [broader](Kind::broader)
    /// kind.
    pub(super) finer: &'static [(Kind, u32)],
}

impl Published {
    /// The background of code, and of the page in the app theme of the same
    /// name.
    pub(in crate::theme) fn background(&self) -> Color {
        rgb(self.background)
    }

    /// The color of text without a color of its own.
    pub(in crate::theme) fn text(&self) -> Color {
        rgb(self.text)
    }

    /// The color of a kind. `None` only for [`Kind::Invalid`], which these
    /// themes don't have here.
    pub(crate) fn color(&self, kind: Kind) -> Option<u32> {
        let [keywords, functions, types, strings, values, comments] = self.colors;
        if let Some((_, color)) = self.finer.iter().find(|(finer, _)| *finer == kind) {
            return Some(*color);
        }
        match kind {
            Kind::Plain => Some(self.text),
            Kind::Keyword => Some(keywords),
            Kind::Function => Some(functions),
            Kind::Type => Some(types),
            Kind::String => Some(strings),
            Kind::Number => Some(values),
            Kind::Comment => Some(comments),
            _ => self.color(kind.broader()?),
        }
    }
}

/// The themes that the user can choose for code. All colors were read in
/// December 2026, from how the named editor shows Rust: VS Code with the
/// semantic colors of rust-analyzer if the theme enables them, and Neovim with
/// Tree-sitter and rust-analyzer. Distinctions that only rust-analyzer makes,
/// such as a function from a library, have the color of the project's own
/// items.
///
/// - Blood: Hemoglobin 0.4.2 for VS Code
/// - Catppuccin: `catppuccin/vscode` 3.19.0
/// - Dracula: `dracula/visual-studio-code` 2.25.1
/// - Gruvbox: `morhetz/gruvbox` at `ef8864b`, in Vim with its own `rust.vim`
/// - Kanagawa: `rebelot/kanagawa.nvim` at `bb85e4b`
/// - Monokai, Solarized: `microsoft/vscode` at `74c7aba`, its built-in themes
/// - Nord: `nordtheme/visual-studio-code` 0.19.0
/// - One: `atom/atom` at `1c3bd35`, with its grammar for Rust
/// - Tokyo City: `huytd/vscode-tokyo-city` 0.2.4
/// - Tokyo Night: `tokyo-night/tokyo-night-vscode-theme` 1.1.2, which has no
///   semantic colors
/// - Tokyo Night Ultra: `huanamigo/tokyo-night-ultra` 0.0.2
pub static PUBLISHED: [Published; 17] = [
    Published {
        id: "blood",
        name: "Blood",
        mode: Mode::Dark,
        background: 0x0A0A0A,
        text: 0xE3E1DD,
        colors: [0xDC1F3A, 0xFFFFFF, 0xA8A195, 0xD1BC8C, 0xD1BC8C, 0x8A8A8A],
        finer: &[
            (Kind::Namespace, 0xE3E1DD),
            (Kind::Tick, 0x686868),
            (Kind::Boolean, 0xDC1F3A),
            (Kind::Constant, 0xA8A195),
            (Kind::Operator, 0x686868),
            (Kind::Punctuation, 0x686868),
        ],
    },
    Published {
        id: "catppuccin-mocha",
        name: "Catppuccin Mocha",
        mode: Mode::Dark,
        background: 0x1E1E2E,
        text: 0xCDD6F4,
        colors: [0xCBA6F7, 0x89B4FA, 0xF9E2AF, 0xA6E3A1, 0xFAB387, 0x9399B2],
        finer: &[
            (Kind::Hash, 0xF9E2AF),
            (Kind::Primitive, 0xCBA6F7),
            (Kind::SelfType, 0xF38BA8),
            (Kind::Variant, 0x94E2D5),
            (Kind::Lifetime, 0x89B4FA),
            (Kind::Receiver, 0xF38BA8),
            (Kind::Escape, 0xF5C2E7),
            (Kind::Operator, 0x94E2D5),
            (Kind::Punctuation, 0x9399B2),
            (Kind::Angle, 0x89DCEB),
            (Kind::Parameter, 0xEBA0AC),
        ],
    },
    Published {
        id: "dracula",
        name: "Dracula",
        mode: Mode::Dark,
        background: 0x282A36,
        text: 0xF8F8F2,
        colors: [0xFF79C6, 0x50FA7B, 0x8BE9FD, 0xF1FA8C, 0xBD93F9, 0x6272A4],
        finer: &[
            (Kind::SelfType, 0xFF79C6),
            (Kind::Variant, 0xF8F8F2),
            (Kind::Namespace, 0xF8F8F2),
            (Kind::This, 0xBD93F9),
            (Kind::Escape, 0xFF79C6),
            (Kind::Parameter, 0xFFB86C),
        ],
    },
    Published {
        id: "gruvbox-dark",
        name: "Gruvbox Dark",
        mode: Mode::Dark,
        background: 0x282828,
        text: 0xEBDBB2,
        colors: [0xFB4934, 0xB8BB26, 0xEBDBB2, 0xB8BB26, 0xD3869B, 0x928374],
        finer: &[
            (Kind::Const, 0xFE8019),
            (Kind::Mut, 0xFE8019),
            (Kind::Macro, 0x8EC07C),
            (Kind::Hash, 0x8EC07C),
            (Kind::Frame, 0x8EC07C),
            (Kind::Declared, 0x83A598),
            (Kind::Derived, 0xFABD2F),
            (Kind::Library, 0xFABD2F),
            (Kind::Primitive, 0xFABD2F),
            (Kind::SelfType, 0xFABD2F),
            (Kind::Filled, 0xB8BB26),
            (Kind::Prelude, 0xD3869B),
            (Kind::Namespace, 0x8EC07C),
            (Kind::Lifetime, 0xFE8019),
            (Kind::Receiver, 0xD3869B),
            (Kind::Escape, 0xFE8019),
            (Kind::Constant, 0xEBDBB2),
            (Kind::Operator, 0xEBDBB2),
            (Kind::Borrow, 0xFE8019),
            (Kind::Path, 0xFE8019),
            (Kind::Colon, 0xEBDBB2),
        ],
    },
    Published {
        id: "kanagawa-wave",
        name: "Kanagawa Wave",
        mode: Mode::Dark,
        background: 0x1F1F28,
        text: 0xDCD7BA,
        colors: [0x957FB8, 0x7E9CD8, 0x7AA89F, 0x98BB6C, 0xD27E99, 0x727169],
        finer: &[
            (Kind::Import, 0xE46876),
            (Kind::Macro, 0xE46876),
            (Kind::Hash, 0x7FB4CA),
            (Kind::Primitive, 0x7FB4CA),
            (Kind::Variant, 0xFFA066),
            (Kind::Lifetime, 0xC0A36E),
            (Kind::Receiver, 0xE46876),
            (Kind::Escape, 0xC0A36E),
            (Kind::Boolean, 0xFFA066),
            (Kind::Constant, 0xFFA066),
            (Kind::Operator, 0xC0A36E),
            (Kind::Arrow, 0x9CABCA),
            (Kind::Path, 0x9CABCA),
            (Kind::Bar, 0x9CABCA),
            (Kind::Punctuation, 0x9CABCA),
            (Kind::Parameter, 0xB8B4D0),
            (Kind::Field, 0xE6C384),
        ],
    },
    Published {
        id: "monokai",
        name: "Monokai",
        mode: Mode::Dark,
        background: 0x272822,
        text: 0xF8F8F2,
        colors: [0xF92672, 0xA6E22E, 0xA6E22E, 0xE6DB74, 0xAE81FF, 0x88846F],
        finer: &[
            (Kind::Storage, 0x66D9EF),
            (Kind::Const, 0xF92672),
            (Kind::Primitive, 0x66D9EF),
            (Kind::SelfType, 0xF92672),
            (Kind::Variant, 0xF8F8F2),
            (Kind::This, 0xFD971F),
            (Kind::Constant, 0xF8F8F2),
            (Kind::Parameter, 0xFD971F),
        ],
    },
    Published {
        id: "nord",
        name: "Nord",
        mode: Mode::Dark,
        background: 0x2E3440,
        text: 0xD8DEE9,
        colors: [0x81A1C1, 0x88C0D0, 0x8FBCBB, 0xA3BE8C, 0xB48EAD, 0x616E88],
        finer: &[
            (Kind::Hash, 0x5E81AC),
            (Kind::Frame, 0x5E81AC),
            (Kind::SelfType, 0x81A1C1),
            (Kind::Variant, 0xD8DEE9),
            (Kind::Namespace, 0xD8DEE9),
            (Kind::Quote, 0xECEFF4),
            (Kind::Escape, 0xEBCB8B),
            (Kind::Boolean, 0x81A1C1),
            (Kind::Constant, 0xD8DEE9),
            (Kind::Punctuation, 0xECEFF4),
        ],
    },
    Published {
        id: "one-dark",
        name: "One Dark",
        mode: Mode::Dark,
        background: 0x282C34,
        text: 0xABB2BF,
        colors: [0xC678DD, 0x61AFEF, 0x56B6C2, 0x98C379, 0xD19A66, 0x5C6370],
        finer: &[
            (Kind::Attribute, 0xD19A66),
            (Kind::Variant, 0xE5C07B),
            (Kind::Namespace, 0xABB2BF),
            (Kind::Lifetime, 0xD19A66),
            (Kind::Receiver, 0xE06C75),
            (Kind::Escape, 0x98C379),
            (Kind::Operator, 0xABB2BF),
            (Kind::Borrow, 0xC678DD),
            (Kind::Field, 0xE06C75),
        ],
    },
    Published {
        id: "solarized-dark",
        name: "Solarized Dark",
        mode: Mode::Dark,
        background: 0x002B36,
        text: 0x839496,
        colors: [0x859900, 0x268BD2, 0xCB4B16, 0x2AA198, 0xD33682, 0x586E75],
        finer: &[
            (Kind::Storage, 0x93A1A1),
            (Kind::Const, 0x859900),
            (Kind::Pub, 0x93A1A1),
            (Kind::Primitive, 0x859900),
            (Kind::SelfType, 0x859900),
            (Kind::Variant, 0x268BD2),
            (Kind::Lifetime, 0x93A1A1),
            (Kind::This, 0x268BD2),
            (Kind::Escape, 0xCB4B16),
            (Kind::Boolean, 0xB58900),
            (Kind::Constant, 0x268BD2),
            (Kind::Variable, 0x268BD2),
        ],
    },
    Published {
        id: "tokyo-night",
        name: "Tokyo Night",
        mode: Mode::Dark,
        background: 0x1A1B26,
        text: 0xA9B1D6,
        colors: [0x89DDFF, 0x7AA2F7, 0xC0CAF5, 0x9ECE6A, 0xFF9E64, 0x51597D],
        finer: &[
            (Kind::Storage, 0xBB9AF7),
            (Kind::Pub, 0x9D7CD8),
            (Kind::Control, 0xBB9AF7),
            (Kind::Attribute, 0xA9B1D6),
            (Kind::Primitive, 0xBB9AF7),
            (Kind::SelfType, 0xF7768E),
            (Kind::Filled, 0x7AA2F7),
            (Kind::Namespace, 0x0DB9D7),
            (Kind::Lifetime, 0xC0CAF5),
            (Kind::Tick, 0x89DDFF),
            (Kind::Receiver, 0xF7768E),
            (Kind::Quote, 0x89DDFF),
            (Kind::Escape, 0x89DDFF),
            (Kind::Backslash, 0xC0CAF5),
            (Kind::Comparison, 0xBB9AF7),
            (Kind::Punctuation, 0x89DDFF),
            (Kind::Variable, 0xC0CAF5),
            (Kind::Access, 0xA9B1D6),
        ],
    },
    Published {
        id: "tokyo-night-ultra",
        name: "Tokyo Night Ultra",
        mode: Mode::Dark,
        background: 0x0A0A0D,
        text: 0xA9B1D6,
        colors: [0x89DDFF, 0x7AA2F7, 0xC0CAF5, 0x9ECE6A, 0xFF9E64, 0x444B6A],
        finer: &[
            (Kind::Storage, 0xBB9AF7),
            (Kind::Pub, 0x9D7CD8),
            (Kind::Control, 0xBB9AF7),
            (Kind::Attribute, 0xA9B1D6),
            (Kind::Primitive, 0xBB9AF7),
            (Kind::SelfType, 0xF7768E),
            (Kind::Filled, 0x7AA2F7),
            (Kind::Namespace, 0x0DB9D7),
            (Kind::Lifetime, 0xC0CAF5),
            (Kind::Tick, 0x89DDFF),
            (Kind::Receiver, 0xF7768E),
            (Kind::Quote, 0x89DDFF),
            (Kind::Escape, 0x89DDFF),
            (Kind::Backslash, 0xC0CAF5),
            (Kind::Constant, 0xE0AF68),
            (Kind::Comparison, 0xBB9AF7),
            (Kind::Punctuation, 0x89DDFF),
            (Kind::Variable, 0xC0CAF5),
            (Kind::Access, 0xA9B1D6),
        ],
    },
    Published {
        id: "tokyo-city",
        name: "Tokyo City",
        mode: Mode::Dark,
        background: 0x1D252C,
        text: 0xD8E2EC,
        colors: [0x89DDFF, 0x7AA2F7, 0xC0F0F5, 0x9ECE6A, 0xFF9E64, 0x526270],
        finer: &[
            (Kind::Storage, 0xBB9AF7),
            (Kind::Pub, 0x9D7CD8),
            (Kind::Control, 0xBB9AF7),
            (Kind::Attribute, 0xD8E2EC),
            (Kind::Primitive, 0xBB9AF7),
            (Kind::SelfType, 0xF7768E),
            (Kind::Filled, 0x7AA2F7),
            (Kind::Namespace, 0x0DB9D7),
            (Kind::Lifetime, 0xC0F0F5),
            (Kind::Tick, 0x89DDFF),
            (Kind::Receiver, 0xF7768E),
            (Kind::Quote, 0x89DDFF),
            (Kind::Escape, 0x89DDFF),
            (Kind::Backslash, 0xC0F0F5),
            (Kind::Constant, 0xE0AF68),
            (Kind::Comparison, 0xBB9AF7),
            (Kind::Punctuation, 0x89DDFF),
            (Kind::Variable, 0xC0F0F5),
            (Kind::Access, 0xD8E2EC),
        ],
    },
    Published {
        id: "catppuccin-latte",
        name: "Catppuccin Latte",
        mode: Mode::Light,
        background: 0xEFF1F5,
        text: 0x4C4F69,
        colors: [0x8839EF, 0x1E66F5, 0xDF8E1D, 0x40A02B, 0xFE640B, 0x7C7F93],
        finer: &[
            (Kind::Hash, 0xDF8E1D),
            (Kind::Primitive, 0x8839EF),
            (Kind::SelfType, 0xD20F39),
            (Kind::Variant, 0x179299),
            (Kind::Lifetime, 0x1E66F5),
            (Kind::Receiver, 0xD20F39),
            (Kind::Escape, 0xEA76CB),
            (Kind::Operator, 0x179299),
            (Kind::Punctuation, 0x7C7F93),
            (Kind::Angle, 0x04A5E5),
            (Kind::Parameter, 0xE64553),
        ],
    },
    Published {
        id: "gruvbox-light",
        name: "Gruvbox Light",
        mode: Mode::Light,
        background: 0xFBF1C7,
        text: 0x3C3836,
        colors: [0x9D0006, 0x79740E, 0x3C3836, 0x79740E, 0x8F3F71, 0x928374],
        finer: &[
            (Kind::Const, 0xAF3A03),
            (Kind::Mut, 0xAF3A03),
            (Kind::Macro, 0x427B58),
            (Kind::Hash, 0x427B58),
            (Kind::Frame, 0x427B58),
            (Kind::Declared, 0x076678),
            (Kind::Derived, 0xB57614),
            (Kind::Library, 0xB57614),
            (Kind::Primitive, 0xB57614),
            (Kind::SelfType, 0xB57614),
            (Kind::Filled, 0x79740E),
            (Kind::Prelude, 0x8F3F71),
            (Kind::Namespace, 0x427B58),
            (Kind::Lifetime, 0xAF3A03),
            (Kind::Receiver, 0x8F3F71),
            (Kind::Escape, 0xAF3A03),
            (Kind::Constant, 0x3C3836),
            (Kind::Operator, 0x3C3836),
            (Kind::Borrow, 0xAF3A03),
            (Kind::Path, 0xAF3A03),
            (Kind::Colon, 0x3C3836),
        ],
    },
    Published {
        id: "kanagawa-lotus",
        name: "Kanagawa Lotus",
        mode: Mode::Light,
        background: 0xF2ECBC,
        text: 0x545464,
        colors: [0x624C83, 0x4D699B, 0x597B75, 0x6F894E, 0xB35B79, 0x8A8980],
        finer: &[
            (Kind::Import, 0xC84053),
            (Kind::Macro, 0xC84053),
            (Kind::Hash, 0x6693BF),
            (Kind::Primitive, 0x6693BF),
            (Kind::Variant, 0xCC6D00),
            (Kind::Lifetime, 0x836F4A),
            (Kind::Receiver, 0xC84053),
            (Kind::Escape, 0x836F4A),
            (Kind::Boolean, 0xCC6D00),
            (Kind::Constant, 0xCC6D00),
            (Kind::Operator, 0x836F4A),
            (Kind::Arrow, 0x4E8CA2),
            (Kind::Path, 0x4E8CA2),
            (Kind::Bar, 0x4E8CA2),
            (Kind::Punctuation, 0x4E8CA2),
            (Kind::Parameter, 0x5D57A3),
            (Kind::Field, 0x77713F),
        ],
    },
    Published {
        id: "one-light",
        name: "One Light",
        mode: Mode::Light,
        background: 0xFAFAFA,
        text: 0x383A42,
        colors: [0xA626A4, 0x4078F2, 0x0184BC, 0x50A14F, 0xB76B01, 0xA0A1A7],
        finer: &[
            (Kind::Attribute, 0xB76B01),
            (Kind::Variant, 0xCB7701),
            (Kind::Namespace, 0x383A42),
            (Kind::Lifetime, 0xB76B01),
            (Kind::Receiver, 0xE45649),
            (Kind::Escape, 0x50A14F),
            (Kind::Operator, 0x383A42),
            (Kind::Borrow, 0xA626A4),
            (Kind::Field, 0xE45649),
        ],
    },
    Published {
        id: "solarized-light",
        name: "Solarized Light",
        mode: Mode::Light,
        background: 0xFDF6E3,
        text: 0x657B83,
        colors: [0x859900, 0x268BD2, 0xCB4B16, 0x2AA198, 0xD33682, 0x93A1A1],
        finer: &[
            (Kind::Storage, 0x586E75),
            (Kind::Const, 0x859900),
            (Kind::Pub, 0x586E75),
            (Kind::Primitive, 0x859900),
            (Kind::SelfType, 0x859900),
            (Kind::Variant, 0x268BD2),
            (Kind::Lifetime, 0x586E75),
            (Kind::This, 0x268BD2),
            (Kind::Escape, 0xCB4B16),
            (Kind::Boolean, 0xB58900),
            (Kind::Constant, 0x268BD2),
            (Kind::Variable, 0x268BD2),
        ],
    },
];

/// Code colors of further themes of the app. Code only has them together with
/// the theme, so the user can't choose them separately. They were read in the
/// same way as [`PUBLISHED`], from the same sources and these:
///
/// - Ferra: `helix-editor/helix` at `ffcec2e`, where its author maintains it
/// - Moonfly: `bluz71/vim-moonfly-colors` at `2b11ac6`
/// - Nightfly: `bluz71/vim-nightfly-colors` at `8bcfc07`
/// - Oxocarbon: `nyoom-engineering/oxocarbon-vscode` 1.3.1
static CLASSIC: [Published; 9] = [
    Published {
        id: "catppuccin-frappe",
        name: "Catppuccin Frappé",
        mode: Mode::Dark,
        background: 0x303446,
        text: 0xC6D0F5,
        colors: [0xCA9EE6, 0x8CAAEE, 0xE5C890, 0xA6D189, 0xEF9F76, 0x949CBB],
        finer: &[
            (Kind::Hash, 0xE5C890),
            (Kind::Primitive, 0xCA9EE6),
            (Kind::SelfType, 0xE78284),
            (Kind::Variant, 0x81C8BE),
            (Kind::Lifetime, 0x8CAAEE),
            (Kind::Receiver, 0xE78284),
            (Kind::Escape, 0xF4B8E4),
            (Kind::Operator, 0x81C8BE),
            (Kind::Punctuation, 0x949CBB),
            (Kind::Angle, 0x99D1DB),
            (Kind::Parameter, 0xEA999C),
        ],
    },
    Published {
        id: "catppuccin-macchiato",
        name: "Catppuccin Macchiato",
        mode: Mode::Dark,
        background: 0x24273A,
        text: 0xCAD3F5,
        colors: [0xC6A0F6, 0x8AADF4, 0xEED49F, 0xA6DA95, 0xF5A97F, 0x939AB7],
        finer: &[
            (Kind::Hash, 0xEED49F),
            (Kind::Primitive, 0xC6A0F6),
            (Kind::SelfType, 0xED8796),
            (Kind::Variant, 0x8BD5CA),
            (Kind::Lifetime, 0x8AADF4),
            (Kind::Receiver, 0xED8796),
            (Kind::Escape, 0xF5BDE6),
            (Kind::Operator, 0x8BD5CA),
            (Kind::Punctuation, 0x939AB7),
            (Kind::Angle, 0x91D7E3),
            (Kind::Parameter, 0xEE99A0),
        ],
    },
    Published {
        id: "tokyo-night-storm",
        name: "Tokyo Night Storm",
        mode: Mode::Dark,
        background: 0x24283B,
        text: 0xA9B1D6,
        colors: [0x89DDFF, 0x7AA2F7, 0xC0CAF5, 0x9ECE6A, 0xFF9E64, 0x5F6996],
        finer: &[
            (Kind::Storage, 0xBB9AF7),
            (Kind::Pub, 0x9D7CD8),
            (Kind::Control, 0xBB9AF7),
            (Kind::Attribute, 0xA9B1D6),
            (Kind::Primitive, 0xBB9AF7),
            (Kind::SelfType, 0xF7768E),
            (Kind::Filled, 0x7AA2F7),
            (Kind::Namespace, 0x2AC3DE),
            (Kind::Lifetime, 0xC0CAF5),
            (Kind::Tick, 0x89DDFF),
            (Kind::Receiver, 0xF7768E),
            (Kind::Quote, 0x89DDFF),
            (Kind::Escape, 0x89DDFF),
            (Kind::Backslash, 0xC0CAF5),
            (Kind::Comparison, 0xBB9AF7),
            (Kind::Punctuation, 0x89DDFF),
            (Kind::Variable, 0xC0CAF5),
            (Kind::Access, 0xA9B1D6),
        ],
    },
    Published {
        id: "kanagawa-dragon",
        name: "Kanagawa Dragon",
        mode: Mode::Dark,
        background: 0x181616,
        text: 0xC5C9C5,
        colors: [0x8992A7, 0x8BA4B0, 0x8EA4A2, 0x8A9A7B, 0xA292A3, 0x737C73],
        finer: &[
            (Kind::Import, 0xC4746E),
            (Kind::Macro, 0xC4746E),
            (Kind::Hash, 0x949FB5),
            (Kind::Primitive, 0x949FB5),
            (Kind::Variant, 0xB6927B),
            (Kind::Lifetime, 0xC4746E),
            (Kind::Receiver, 0xC4746E),
            (Kind::Escape, 0xC4746E),
            (Kind::Boolean, 0xB6927B),
            (Kind::Constant, 0xB6927B),
            (Kind::Operator, 0xC4746E),
            (Kind::Arrow, 0x9E9B93),
            (Kind::Path, 0x9E9B93),
            (Kind::Bar, 0x9E9B93),
            (Kind::Punctuation, 0x9E9B93),
            (Kind::Parameter, 0xA6A69C),
            (Kind::Field, 0xC4B28A),
        ],
    },
    Published {
        id: "moonfly",
        name: "Moonfly",
        mode: Mode::Dark,
        background: 0x080808,
        text: 0xC6C6C6,
        colors: [0xCF87E8, 0x74B2FF, 0x36C692, 0xC6C684, 0xDE935F, 0x949494],
        finer: &[
            (Kind::Macro, 0x79DAC8),
            (Kind::Hash, 0xE65E72),
            (Kind::Variant, 0x79DAC8),
            (Kind::Prelude, 0x8CC85F),
            (Kind::Namespace, 0x79DAC8),
            (Kind::Lifetime, 0x74B2FF),
            (Kind::Tick, 0xCF87E8),
            (Kind::Receiver, 0x8CC85F),
            (Kind::Escape, 0xE65E72),
            (Kind::Boolean, 0xE65E72),
            (Kind::Constant, 0x79DAC8),
            (Kind::Operator, 0xE65E72),
            (Kind::Bar, 0xC6C6C6),
            (Kind::Separator, 0xE65E72),
            (Kind::Parameter, 0xE196A2),
            (Kind::Field, 0xADADF3),
        ],
    },
    Published {
        id: "nightfly",
        name: "Nightfly",
        mode: Mode::Dark,
        background: 0x011627,
        text: 0xC3CCDC,
        colors: [0xC792EA, 0x82AAFF, 0x21C7A8, 0xECC48D, 0xF78C6C, 0x7C8F8F],
        finer: &[
            (Kind::Macro, 0x7FDBCA),
            (Kind::Hash, 0xFF5874),
            (Kind::Variant, 0x7FDBCA),
            (Kind::Prelude, 0xA1CD5E),
            (Kind::Namespace, 0x7FDBCA),
            (Kind::Lifetime, 0x82AAFF),
            (Kind::Tick, 0xC792EA),
            (Kind::Receiver, 0xA1CD5E),
            (Kind::Escape, 0xFF5874),
            (Kind::Boolean, 0xFF5874),
            (Kind::Constant, 0x7FDBCA),
            (Kind::Operator, 0xFF5874),
            (Kind::Bar, 0xC3CCDC),
            (Kind::Separator, 0xFF5874),
            (Kind::Parameter, 0xE39AA6),
            (Kind::Field, 0xB0B2F4),
        ],
    },
    Published {
        id: "oxocarbon",
        name: "Oxocarbon",
        mode: Mode::Dark,
        background: 0x161616,
        text: 0xF2F4F8,
        colors: [0x33B1FF, 0xFF7EB6, 0x3DDBD9, 0xBE95FF, 0x82CFFF, 0x6F6F6F],
        finer: &[
            (Kind::Storage, 0x78A9FF),
            (Kind::Fn, 0x3DDBD9),
            (Kind::Control, 0x78A9FF),
            (Kind::SelfType, 0x78A9FF),
            (Kind::Variant, 0x82CFFF),
            (Kind::Receiver, 0x78A9FF),
            (Kind::This, 0xFFFFFF),
            (Kind::Constant, 0xFFFFFF),
            (Kind::Operator, 0x3DDBD9),
            (Kind::Variable, 0xFFFFFF),
            (Kind::Field, 0x08BDBA),
        ],
    },
    Published {
        id: "ferra",
        name: "Ferra",
        mode: Mode::Dark,
        background: 0x2B292D,
        text: 0xFECDB2,
        colors: [0xD1D1E0, 0xFFA07A, 0xF6B6C9, 0xB1B695, 0xB1B695, 0x6F5D63],
        finer: &[
            (Kind::Macro, 0xD1D1E0),
            (Kind::Attribute, 0xFECDB2),
            (Kind::Namespace, 0xFECDB2),
            (Kind::Lifetime, 0xB1B695),
            (Kind::Receiver, 0xF6B6C9),
            (Kind::Path, 0xFECDB2),
            (Kind::Bar, 0xFECDB2),
        ],
    },
    Published {
        id: "tokyo-night-light",
        name: "Tokyo Night Light",
        mode: Mode::Light,
        background: 0xE6E7ED,
        text: 0x343B59,
        colors: [0x006C86, 0x2959AA, 0x343B58, 0x385F0D, 0x965027, 0x888B94],
        finer: &[
            (Kind::Storage, 0x65359D),
            (Kind::Pub, 0x7B43BA),
            (Kind::Control, 0x65359D),
            (Kind::Attribute, 0x343B59),
            (Kind::Primitive, 0x65359D),
            (Kind::SelfType, 0x8C4351),
            (Kind::Filled, 0x2959AA),
            (Kind::Namespace, 0x006C86),
            (Kind::Lifetime, 0x343B58),
            (Kind::Tick, 0x006C86),
            (Kind::Receiver, 0x8C4351),
            (Kind::Quote, 0x006C86),
            (Kind::Escape, 0x363C4D),
            (Kind::Backslash, 0x343B58),
            (Kind::Comparison, 0x65359D),
            (Kind::Punctuation, 0x006C86),
            (Kind::Variable, 0x343B58),
            (Kind::Access, 0x343B59),
        ],
    },
];

/// Find a theme by id, among those that the user can choose for code.
pub fn find(id: &str) -> Option<&'static Published> {
    PUBLISHED.iter().find(|it| it.id == id)
}

/// Find a theme by id, among all of them.
pub(crate) fn known(id: &str) -> Option<&'static Published> {
    find(id).or_else(|| CLASSIC.iter().find(|it| it.id == id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_names_only_what_differs_and_each_kind_once() {
        for theme in PUBLISHED.iter().chain(&CLASSIC) {
            for (index, (kind, color)) in theme.finer.iter().enumerate() {
                let before = &theme.finer[..index];
                assert!(before.iter().all(|(other, _)| other != kind), "{kind:?}");
                let broader = theme.color(kind.broader().unwrap());
                assert_ne!(broader, Some(*color), "{kind:?} in {}", theme.name);
            }
        }
    }

    #[test]
    fn every_kind_but_a_mistake_has_a_color_in_every_theme() {
        for theme in PUBLISHED.iter().chain(&CLASSIC) {
            for kind in Kind::ALL {
                let color = theme.color(kind);
                assert_eq!(color.is_none(), kind == Kind::Invalid, "{kind:?}");
            }
        }
    }
}
