//! Saves and loads the appearance settings, in `appearance.json`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ui::font::typography::{self, Field};
use ui::theme;
use ui::theme::scheme::{self, Mode, Part, Tint};

use super::{Choice, Pair, Pick, code, custom, font};
use crate::panes::{channel, name};
use crate::storage;

/// The version of the format. In version 1, colors had no lightness, and their
/// strength had another scale.
const VERSION: u32 = 2;

/// The appearance settings that are saved.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub choice: Choice,
    pub pair: Pair,
    pub custom: custom::Themes,
    pub names: name::Style,
    pub channels: channel::Style,
    pub is_compact: bool,
    pub hides_timestamps: bool,
    pub uses_software: bool,
    pub has_gradient: bool,
    pub code: code::Saved,
    pub fonts: font::Saved,
    pub typography: typography::Settings,
    pub hides_previews: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            choice: Choice::default(),
            pair: Pair::default(),
            custom: custom::Themes::default(),
            names: name::Style::default(),
            channels: channel::Style::default(),
            is_compact: false,
            hides_timestamps: false,
            uses_software: false,
            has_gradient: true,
            code: code::Saved::default(),
            fonts: font::Saved::default(),
            typography: typography::Settings::default(),
            hides_previews: false,
        }
    }
}

/// The JSON format. Every field can be missing, so that older and newer
/// versions can read each other's files.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct File {
    version: u32,
    /// `device`, `custom-dark`, `custom-light`, or the id of a built-in theme.
    /// Here and in the two fields below, earlier versions wrote `custom` for the
    /// theme in the field `custom`.
    theme: String,
    /// The themes for light mode and dark mode: a custom theme or the id of a
    /// built-in theme.
    light: String,
    dark: String,
    custom_dark: Option<Custom>,
    custom_light: Option<Custom>,
    /// The only custom theme in files of earlier versions. It is read, but no
    /// longer written.
    #[serde(skip_serializing)]
    custom: Option<Custom>,
    colorful_names: bool,
    colorful_channels: bool,
    compact_chat: bool,
    hides_timestamps: bool,
    software_rendering: bool,
    /// Whether built-in themes have a gradient. A missing value means yes.
    /// Another field, `classic_gradient`, is ignored: the first release always
    /// wrote it, so its value doesn't show what the user chose.
    gradient: Option<bool>,
    /// Empty for the colors of the theme, `custom`, or the id of a code theme.
    code: String,
    custom_code: Code,
    /// Missing names use the bundled fonts.
    #[serde(skip_serializing_if = "Option::is_none")]
    interface_font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    code_font: Option<String>,
    /// Read each override separately so a malformed one doesn't discard the
    /// rest of the user's settings.
    #[serde(skip_serializing_if = "Value::is_null")]
    typography: Value,
    hides_previews: bool,
}

fn key(field: Field) -> &'static str {
    match field {
        Field::InterfaceSize => "interface_size",
        Field::InterfaceWeight => "interface_weight",
        Field::MessageSize => "message_size",
        Field::MessageWeight => "message_weight",
        Field::MessageSpacing => "message_spacing",
        Field::MessageHeight => "message_height",
        Field::CodeSize => "code_size",
        Field::CodeWeight => "code_weight",
        Field::CodeSpacing => "code_spacing",
        Field::CodeHeight => "code_height",
    }
}

fn typography(record: &Value) -> typography::Settings {
    let mut settings = typography::Settings::default();
    for field in Field::ALL {
        if let Some(value) = record.get(key(field)).and_then(Value::as_f64) {
            // A fractional weight could round to an allowed choice as f32.
            if field.is_weight() && value.fract() != 0.0 {
                continue;
            }
            settings.set(field, value as f32);
        }
    }
    settings
}

/// Keep the exact defaults of future versions for every untouched field.
fn overrides(settings: typography::Settings) -> Value {
    let defaults = typography::Settings::default();
    let mut record = Value::Null;
    for field in Field::ALL {
        if settings.get(field) != defaults.get(field) {
            record[key(field)] = settings.get(field).into();
        }
    }
    record
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Custom {
    /// The mode of the only custom theme in files of earlier versions. The two
    /// custom themes have a field each, so it is no longer written.
    #[serde(skip_serializing)]
    light: bool,
    first: Option<Color>,
    second: Option<Color>,
    /// Missing if it is derived from the first color.
    #[serde(skip_serializing_if = "Option::is_none")]
    accent: Option<Color>,
    /// These are missing if they have their default.
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    green: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    yellow: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    red: Option<Color>,
}

/// The custom colors of code. Missing ones come from the theme.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Code {
    /// The id of the code theme that they were copied from.
    #[serde(skip_serializing_if = "String::is_empty")]
    base: String,
    keywords: Option<Color>,
    functions: Option<Color>,
    types: Option<Color>,
    strings: Option<Color>,
    values: Option<Color>,
    comments: Option<Color>,
    background: Option<Color>,
}

impl Code {
    fn slot(&mut self, part: theme::code::Part) -> &mut Option<Color> {
        use theme::code::Part;

        match part {
            Part::Keywords => &mut self.keywords,
            Part::Functions => &mut self.functions,
            Part::Types => &mut self.types,
            Part::Strings => &mut self.strings,
            Part::Values => &mut self.values,
            Part::Comments => &mut self.comments,
            Part::Background => &mut self.background,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
struct Color {
    hue: f32,
    strength: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    lightness: Option<f32>,
}

impl From<Tint> for Color {
    fn from(tint: Tint) -> Self {
        Self {
            hue: tint.hue(),
            strength: tint.strength(),
            lightness: Some(tint.lightness()),
        }
    }
}

impl Color {
    fn tint(self, part: Part, mode: Mode) -> Tint {
        let (hue, strength) = (self.hue.clamp(0.0, 360.0), self.strength.clamp(0.0, 1.0));
        match self.lightness {
            Some(lightness) => Tint::new(hue, strength, lightness),
            None => Tint::fitting(part, mode, hue, strength),
        }
    }
}

impl From<scheme::Custom> for Custom {
    fn from(custom: scheme::Custom) -> Self {
        Self {
            light: custom.mode == Mode::Light,
            first: Some(custom.first.into()),
            second: custom.second.map(Into::into),
            accent: custom.accent.map(Into::into),
            text: custom.text.map(Into::into),
            green: custom.green.map(Into::into),
            yellow: custom.yellow.map(Into::into),
            red: custom.red.map(Into::into),
        }
    }
}

impl Custom {
    /// The custom theme of this mode. Colors that don't fit the mode are made
    /// lighter or darker.
    fn theme(self, mode: Mode) -> scheme::Custom {
        let first = match self.first {
            Some(color) => color.tint(Part::First, mode),
            None => scheme::Custom::new(mode).first,
        };
        // Earlier versions always wrote an accent, even if the user hadn't
        // chosen one. One that equals the derived accent is dropped.
        let tint = |color: Option<Color>, part| color.map(|color| color.tint(part, mode));
        let accent = tint(self.accent, Part::Accent);
        let accent = accent.filter(|tint| *tint != Tint::accent_of(first, mode));
        scheme::Custom {
            mode,
            first,
            second: tint(self.second, Part::Second),
            accent,
            text: tint(self.text, Part::Text),
            green: tint(self.green, Part::Green),
            yellow: tint(self.yellow, Part::Yellow),
            red: tint(self.red, Part::Red),
        }
        .limited()
    }
}

/// Tests run in parallel, so each thread uses its own file.
fn path() -> PathBuf {
    let folder = crate::directory::config();
    #[cfg(test)]
    let folder = folder.join(format!("{:?}", std::thread::current().id()));
    folder.join("appearance.json")
}

/// Load the settings. Missing or damaged values get their defaults.
pub fn load() -> Saved {
    let path = path();
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Saved::default();
    };
    let file: File = serde_json::from_str(&text).unwrap_or_else(|error| {
        tracing::warn!("{} can not be read: {error}", path.display());
        File::default()
    });
    // The mode of the only custom theme of an earlier version.
    let old = match &file.custom {
        Some(custom) if custom.light => Mode::Light,
        _ => Mode::Dark,
    };
    let choice = match file.theme.as_str() {
        "" => Choice::default(),
        "device" => Choice::Device,
        _ => Choice::Fixed(pick(file.theme, old)),
    };
    let mut custom = custom::Themes::default();
    for (mode, saved) in [
        (old, file.custom),
        (Mode::Dark, file.custom_dark),
        (Mode::Light, file.custom_light),
    ] {
        if let Some(saved) = saved {
            custom.put(saved.theme(mode));
        }
    }
    let mut colors = file.custom_code;
    let mut own_code = theme::code::Custom::default();
    for part in theme::code::Part::ALL {
        // A color without a lightness gets a medium one.
        let tint = colors
            .slot(part)
            .map(|it| it.tint(Part::Accent, Mode::Dark));
        own_code.set(part, tint);
    }
    let own_code = own_code.copied_from(theme::code::find(&colors.base));
    Saved {
        choice,
        pair: Pair::restore(pick(file.light, old), pick(file.dark, old)),
        custom,
        names: if file.colorful_names {
            name::Style::Colorful
        } else {
            name::Style::Plain
        },
        channels: if file.colorful_channels {
            channel::Style::Colorful
        } else {
            channel::Style::Plain
        },
        is_compact: file.compact_chat,
        hides_timestamps: file.hides_timestamps,
        uses_software: file.software_rendering,
        has_gradient: file.gradient.unwrap_or(true),
        code: code::Saved {
            choice: match file.code.as_str() {
                "" => code::Choice::Match,
                "custom" => code::Choice::Custom,
                _ => code::Choice::Published(file.code),
            },
            custom: own_code,
        },
        fonts: font::Saved {
            interface: file.interface_font,
            code: file.code_font,
        },
        typography: typography(&file.typography),
        hides_previews: file.hides_previews,
    }
}

/// The theme that a word in the file stands for. `old` is the mode of the only
/// custom theme of an earlier version.
fn pick(word: String, old: Mode) -> Pick {
    match word.as_str() {
        "custom-dark" => Pick::Custom(Mode::Dark),
        "custom-light" => Pick::Custom(Mode::Light),
        "custom" => Pick::Custom(old),
        id => Pick::BuiltIn(scheme::latest(id).to_owned()),
    }
}

fn word(pick: &Pick) -> String {
    match pick {
        Pick::BuiltIn(id) => id.clone(),
        Pick::Custom(Mode::Dark) => "custom-dark".to_owned(),
        Pick::Custom(Mode::Light) => "custom-light".to_owned(),
    }
}

/// Save the settings. This runs on the UI thread, because the file is small and
/// background tasks could write changes in the wrong order.
pub fn save(saved: &Saved) {
    let base = saved.code.custom.base();
    let mut custom_code = Code {
        base: base.map(|it| it.id.to_owned()).unwrap_or_default(),
        ..Code::default()
    };
    for part in theme::code::Part::ALL {
        *custom_code.slot(part) = saved.code.custom.get(part).map(Into::into);
    }
    let file = File {
        version: VERSION,
        theme: match &saved.choice {
            Choice::Device => "device".to_owned(),
            Choice::Fixed(pick) => word(pick),
        },
        light: word(saved.pair.get(Mode::Light)),
        dark: word(saved.pair.get(Mode::Dark)),
        custom_dark: Some(saved.custom.get(Mode::Dark).into()),
        custom_light: Some(saved.custom.get(Mode::Light).into()),
        custom: None,
        colorful_names: saved.names == name::Style::Colorful,
        colorful_channels: saved.channels == channel::Style::Colorful,
        compact_chat: saved.is_compact,
        hides_timestamps: saved.hides_timestamps,
        software_rendering: saved.uses_software,
        gradient: Some(saved.has_gradient),
        code: match &saved.code.choice {
            code::Choice::Match => String::new(),
            code::Choice::Custom => "custom".to_owned(),
            code::Choice::Published(id) => id.clone(),
        },
        custom_code,
        interface_font: saved.fonts.interface.clone(),
        code_font: saved.fonts.code.clone(),
        typography: overrides(saved.typography),
        hides_previews: saved.hides_previews,
    };
    if let Err(error) = write(&file) {
        tracing::warn!("The appearance was not saved: {error}");
    }
}

fn write(file: &File) -> std::io::Result<()> {
    storage::write(&path(), &serde_json::to_vec_pretty(file)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Saved {
        let path = path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        load()
    }

    #[test]
    fn a_missing_or_damaged_file_gives_the_defaults() {
        let defaults = Saved::default();
        assert_eq!(load(), defaults);
        for text in ["", "{", "[]", "{}", r#"{"theme": 3}"#, "\u{0}\u{1}"] {
            assert_eq!(read(text), defaults, "{text}");
        }
    }

    #[test]
    fn font_metrics_are_bounded_and_bad_values_do_not_affect_other_settings() {
        let saved = read(
            r#"{"compact_chat": true, "typography": {
                "interface_size": "bad", "message_size": 1000, "message_spacing": -9,
                "message_height": null, "code_height": 1.6, "unknown": true
            }}"#,
        );
        assert!(saved.is_compact);
        let mut expected = typography::Settings::default();
        expected.set(Field::MessageSize, Field::MessageSize.max());
        expected.set(Field::MessageSpacing, Field::MessageSpacing.min());
        expected.set(Field::CodeHeight, 1.6);
        assert_eq!(saved.typography, expected);
        let saved = read(r#"{"code_font": "Georgia", "typography": []}"#);
        assert_eq!(saved.fonts.code.as_deref(), Some("Georgia"));
        assert_eq!(saved.typography, typography::Settings::default());
    }

    #[test]
    fn unsupported_weights_leave_their_defaults_without_losing_other_settings() {
        let saved = read(
            r#"{"typography": {
                "interface_weight": 300, "message_weight": 550, "code_weight": 500.000001,
                "message_size": 17
            }}"#,
        );
        let mut expected = typography::Settings::default();
        expected.set(Field::MessageSize, 17.0);
        assert_eq!(saved.typography, expected);
    }

    #[test]
    fn all_font_weights_round_trip_independently() {
        let mut saved = read(
            r#"{"typography": {"interface_weight": 700, "message_weight": 400, "code_weight": 600}}"#,
        );
        assert_eq!(
            saved.typography.interface_weight(),
            typography::Weight::Bold
        );
        assert_eq!(
            saved.typography.message().weight,
            typography::Weight::Regular
        );
        assert_eq!(saved.typography.code().weight, typography::Weight::Semibold);
        for field in [
            Field::InterfaceWeight,
            Field::MessageWeight,
            Field::CodeWeight,
        ] {
            for value in [400.0, 500.0, 600.0, 700.0] {
                saved.typography.set(field, value);
                save(&saved);
                assert_eq!(load().typography, saved.typography);
            }
        }
    }

    #[test]
    fn only_overridden_metrics_are_written() {
        let mut saved = Saved::default();
        save(&saved);
        let record = || serde_json::from_slice::<Value>(&std::fs::read(path()).unwrap()).unwrap();
        assert!(record().get("typography").is_none());
        saved.typography.set(Field::MessageSize, 17.0);
        save(&saved);
        assert_eq!(
            record()["typography"],
            serde_json::json!({"message_size": 17.0})
        );
        for field in Field::ALL {
            saved.typography.set(field, field.max());
        }
        save(&saved);
        assert_eq!(load().typography, saved.typography);
    }

    #[test]
    fn a_color_from_the_first_version_looks_as_it_did() {
        let saved = read(
            r#"{"version": 1, "theme": "custom", "custom": {"light": false,
                "first": {"hue": 265.0, "strength": 0.5},
                "second": {"hue": 330.0, "strength": 0.5},
                "accent": {"hue": 277.0, "strength": 0.9}}}"#,
        );
        assert_eq!(saved.custom, custom::Themes::default());
        assert_eq!(saved.choice, Choice::Fixed(Pick::Custom(Mode::Dark)));
    }

    #[test]
    fn an_accent_that_someone_chose_stays() {
        let accent = |hue: f32| {
            let saved = read(&format!(
                r#"{{"version": 2, "custom": {{"light": true,
                    "first": {{"hue": 80.0, "strength": 0.5, "lightness": 0.9}},
                    "accent": {{"hue": {hue}, "strength": 0.4, "lightness": 0.5}}}}}}"#,
            ));
            saved.custom.get(Mode::Light).accent
        };
        assert_eq!(accent(300.0), Some(Tint::new(300.0, 0.4, 0.5)));
        assert_eq!(accent(92.0), Some(Tint::new(92.0, 0.4, 0.5)));
    }

    #[test]
    fn a_pair_that_does_not_fit_gets_the_default_of_its_mode() {
        let pair = |text| {
            let saved = read(text);
            let ids = [Mode::Light, Mode::Dark].map(|mode| word(saved.pair.get(mode)));
            assert_eq!(saved.choice, Choice::Device);
            ids.join(" ")
        };
        // A file from a version that couldn't choose the two themes yet.
        assert_eq!(pair(r#"{"version": 2, "theme": "device"}"#), "light dark");
        for (text, expected) in [
            (
                r#"{"theme": "device", "light": "lilac", "dark": "juniper"}"#,
                "lilac juniper",
            ),
            (
                r#"{"theme": "device", "light": "juniper", "dark": "lilac"}"#,
                "light dark",
            ),
            (
                r#"{"theme": "device", "light": "new", "dark": "newer"}"#,
                "light dark",
            ),
            (
                r#"{"theme": "device", "light": "custom-dark", "dark": "custom-light"}"#,
                "light dark",
            ),
            (
                r#"{"theme": "device", "light": "custom-light", "dark": "custom-dark"}"#,
                "custom-light custom-dark",
            ),
            (
                r#"{"theme": "device", "light": "custom", "dark": "custom"}"#,
                "light custom-dark",
            ),
        ] {
            assert_eq!(pair(text), expected, "{text}");
        }
    }

    #[test]
    fn an_unknown_or_missing_theme_is_replaced_by_the_default() {
        let saved = read(r#"{"theme": "deep-water", "dark": "kelp"}"#);
        assert_eq!(saved.choice, Choice::Fixed(Pick::BuiltIn("canard".into())));
        assert_eq!(word(saved.pair.get(Mode::Dark)), "juniper");
    }

    #[test]
    fn themes_have_a_gradient_unless_the_new_field_says_otherwise() {
        for (text, has_gradient) in [
            (r#"{"theme": "ash"}"#, true),
            (r#"{"classic_gradient": false}"#, true),
            (r#"{"gradient": false}"#, false),
            (r#"{"gradient": true}"#, true),
        ] {
            assert_eq!(read(text).has_gradient, has_gradient, "{text}");
        }
    }

    #[test]
    fn a_copy_of_a_code_theme_is_still_one_when_it_is_read_again() {
        for theme in &theme::code::PUBLISHED {
            let mut saved = Saved::default();
            saved.code.choice = code::Choice::Custom;
            saved.code.custom = theme.into();
            save(&saved);
            assert_eq!(load().code, saved.code, "{}", theme.name);
            let part = theme::code::Part::Strings;
            saved.code.custom.set(part, Some(Tint::new(30.0, 0.7, 0.5)));
            save(&saved);
            let custom = load().code.custom;
            assert_eq!(custom, saved.code.custom, "{}", theme.name);
            assert_eq!(custom.base(), Some(theme));
        }
    }

    #[test]
    fn colors_of_code_from_before_there_were_copies_stay() {
        use theme::code::Part;

        let strings = Tint::new(30.0, 0.7, 0.5);
        for base in ["", r#""base": "new","#, r#""base": "dracula","#] {
            let custom = read(&format!(
                r#"{{"theme": "ash", "code": "custom", "custom_code": {{{base}
                    "strings": {{"hue": 30.0, "strength": 0.7, "lightness": 0.5}}}}}}"#,
            ))
            .code
            .custom;
            assert_eq!(custom.get(Part::Strings), Some(strings));
            assert_eq!(custom.get(Part::Keywords), None);
            assert_eq!(custom.base(), None);
        }
    }

    #[test]
    fn missing_fields_get_their_default() {
        let saved = read(r#"{"theme": "ash", "custom": {"light": true}, "new": 1}"#);
        assert_eq!(saved.choice, Choice::Fixed(Pick::BuiltIn("ash".into())));
        let light = saved.custom.get(Mode::Light);
        assert_eq!(light.first, scheme::Custom::new(Mode::Light).first);
        assert_eq!(light.second, None);
    }

    /// The only custom theme of version 0.1.1, as it was saved, and its colors.
    fn old_custom(is_light: bool, lightness: f32) -> (String, scheme::Custom) {
        let json = format!(
            r##"{{
                "light": {is_light},
                "first": {{"hue": 200.0, "strength": 0.25, "lightness": {lightness}}},
                "second": {{"hue": 90.0, "strength": 0.5, "lightness": {lightness}}},
                "accent": {{"hue": 20.0, "strength": 0.75, "lightness": 0.5}},
                "text": {{"hue": 30.0, "strength": 0.125, "lightness": 0.375}},
                "red": {{"hue": 10.0, "strength": 1.0, "lightness": 0.625}}
            }}"##
        );
        let mode = if is_light { Mode::Light } else { Mode::Dark };
        let custom = scheme::Custom {
            first: Tint::new(200.0, 0.25, lightness),
            second: Some(Tint::new(90.0, 0.5, lightness)),
            accent: Some(Tint::new(20.0, 0.75, 0.5)),
            text: Some(Tint::new(30.0, 0.125, 0.375)),
            red: Some(Tint::new(10.0, 1.0, 0.625)),
            ..scheme::Custom::new(mode)
        };
        (json, custom)
    }

    #[test]
    fn an_old_light_custom_theme_stays_the_one_for_light_mode() {
        let (json, custom) = old_custom(true, 0.875);
        let saved = read(&format!(
            r#"{{"version": 2, "theme": "device", "light": "custom",
                "dark": "classic-nord", "custom": {json}, "colorful_names": true,
                "gradient": true, "code": "", "custom_code": {{}},
                "hides_previews": false}}"#
        ));
        assert_eq!(saved.choice, Choice::Device);
        assert_eq!(saved.names, name::Style::Colorful);
        assert_eq!(saved.channels, channel::Style::Plain);
        assert!(!saved.is_compact);
        assert!(!saved.hides_timestamps && !saved.uses_software);
        assert_eq!(saved.pair.get(Mode::Light), &Pick::Custom(Mode::Light));
        let nord = Pick::BuiltIn("classic-nord".into());
        assert_eq!(saved.pair.get(Mode::Dark), &nord);
        assert_eq!(saved.custom.get(Mode::Light), custom);
        let default = scheme::Custom::new(Mode::Dark);
        assert_eq!(saved.custom.get(Mode::Dark), default);
        // Nothing changes when it is saved in the new format.
        save(&saved);
        assert_eq!(load(), saved);
    }

    #[test]
    fn an_old_dark_custom_theme_stays_the_fixed_theme() {
        let (json, custom) = old_custom(false, 0.25);
        let saved = read(&format!(
            r#"{{"version": 2, "theme": "custom", "light": "light", "dark": "dark",
                "custom": {json}}}"#
        ));
        assert_eq!(saved.choice, Choice::Fixed(Pick::Custom(Mode::Dark)));
        assert_eq!(saved.custom.get(Mode::Dark), custom);
        let default = scheme::Custom::new(Mode::Light);
        assert_eq!(saved.custom.get(Mode::Light), default);
        save(&saved);
        assert_eq!(load(), saved);
    }

    #[test]
    fn an_old_file_without_a_custom_theme_gets_both_defaults() {
        let saved = read(r#"{"version": 2, "theme": "embers", "light": "lilac"}"#);
        assert_eq!(saved.custom, custom::Themes::default());
        assert_eq!(saved.choice, Choice::Fixed(Pick::BuiltIn("embers".into())));
        assert_eq!(word(saved.pair.get(Mode::Light)), "lilac");
    }

    #[test]
    fn both_custom_themes_are_saved() {
        let mut saved = Saved::default();
        for (is_light, lightness) in [(true, 0.875), (false, 0.25)] {
            let (_, custom) = old_custom(is_light, lightness);
            saved.custom.put(custom);
        }
        save(&saved);
        assert_eq!(load(), saved);
    }
}
