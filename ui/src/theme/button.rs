//! What can be pressed.

use iced::border;
use iced::widget::button::{Status, Style};
use icedcn::Color;

use crate::theme::contrast;
use crate::theme::scheme::{HOVER, Mode};
use crate::{Theme, theme};

/// How much of the text color the open section takes on.
const SELECTED: f32 = 0.12;

/// The main action of a form.
pub fn primary(theme: &Theme, status: Status) -> Style {
    let role = &theme.primary;
    solid(role.base, role.foreground, away(role.foreground), status)
}

/// Another way to go on.
pub fn secondary(theme: &Theme, status: Status) -> Style {
    let ink = theme.neutral.foreground;
    solid(theme.muted.base, ink, ink, status)
}

/// An action that signs out or destroys something.
pub fn danger(theme: &Theme, status: Status) -> Style {
    let role = &theme.destructive;
    solid(role.base, role.foreground, away(role.foreground), status)
}

/// A list to show, by its name alone. The one in view is `active`.
pub fn tab(active: bool) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        let ink = if active {
            theme.sidebar.foreground
        } else if is_lit(status) {
            theme.neutral.foreground
        } else {
            theme.muted.foreground
        };
        surface(Color::TRANSPARENT, ink, theme::RADIUS)
    }
}

/// A round action at the end of a row.
pub fn round(theme: &Theme, status: Status) -> Style {
    let ink = theme.neutral.foreground;
    let (strength, ink) = if is_lit(status) {
        (SELECTED, ink)
    } else {
        (0.06, theme.muted.foreground)
    };
    surface(theme.neutral.foreground.alpha(strength), ink, 100.0)
}

/// A button for leaving what a bar tells of. It is a disc in the color of text
/// under the pointer.
pub fn dismiss(theme: &Theme, status: Status) -> Style {
    let (fill, ink) = if is_lit(status) {
        (theme.neutral.foreground, theme.neutral.base)
    } else {
        (Color::TRANSPARENT, theme.muted.foreground)
    };
    surface(fill, ink, 100.0)
}

/// Something new that is there to be had.
pub fn offer(theme: &Theme, status: Status) -> Style {
    let ink = theme.success.base;
    let strength = if is_lit(status) { 0.28 } else { 0.18 };
    surface(ink.alpha(strength), ink, 100.0)
}

/// A round button on a colored band.
pub fn veiled(_theme: &Theme, status: Status) -> Style {
    let strength = if is_lit(status) { 0.55 } else { 0.35 };
    surface(Color::BLACK.alpha(strength), Color::WHITE, 100.0)
}

/// An action whose surface only shows under the pointer.
pub fn quiet(theme: &Theme, status: Status) -> Style {
    let strength = match status {
        Status::Active | Status::Disabled => 0.0,
        Status::Hovered => 0.06,
        Status::Pressed => 0.09,
    };
    surface(
        theme.neutral.foreground.alpha(strength),
        theme.neutral.foreground,
        theme::RADIUS,
    )
}

/// No surface at all. Its content shows what it is.
pub fn bare(theme: &Theme, _status: Status) -> Style {
    surface(Color::TRANSPARENT, theme.neutral.foreground, theme::RADIUS)
}

/// A row to open. The open one is `active`.
pub fn row(active: bool) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        if active {
            let role = &theme.sidebar.accent;
            surface(role.base, role.foreground, theme::RADIUS)
        } else {
            quiet(theme, status)
        }
    }
}

/// A section to open, listed on a floating panel. The open one is `active`.
///
/// The sidebar's own color for an open [`row`] is mixed for the sidebar. On a
/// panel, which is lighter, it would hardly show in the dark themes.
pub fn section(active: bool) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        if active {
            let ink = theme.neutral.foreground;
            // A strong color could be as light as the panel once they mix.
            let wash = Color {
                c: ink.c.min(0.05),
                ..ink
            };
            surface(wash.alpha(SELECTED), ink, theme::RADIUS)
        } else {
            quiet(theme, status)
        }
    }
}

/// An item of a menu. The keyboard lights it up as the pointer does.
pub fn menu_item(is_danger: bool) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        let (wash, hovered) = if is_danger {
            (theme.destructive.base, 0.2)
        } else {
            (theme.popover.foreground, HOVER)
        };
        let strength = match status {
            Status::Active | Status::Disabled => 0.0,
            Status::Hovered => hovered,
            Status::Pressed => hovered + 0.04,
        };
        let fill = wash.alpha(strength);
        let ink = if is_danger {
            let mode = if theme.neutral.is_dark {
                Mode::Dark
            } else {
                Mode::Light
            };
            let ground = fill.over(theme.popover.base);
            let red = theme.destructive.tint_text;
            contrast::readable(red, &[ground], mode, contrast::TEXT)
        } else {
            theme.popover.foreground
        };
        surface(fill, ink, theme::RADIUS)
    }
}

/// A word that does something, among other small words.
pub fn word(theme: &Theme, status: Status) -> Style {
    let ink = match status {
        Status::Active => theme.primary.tint_text,
        Status::Hovered | Status::Pressed => theme.neutral.foreground,
        Status::Disabled => theme.muted.foreground.alpha(0.6),
    };
    surface(Color::TRANSPARENT, ink, theme::RADIUS)
}

/// The heading of a group of rows, which has no surface of its own.
pub fn heading(theme: &Theme, _status: Status) -> Style {
    surface(Color::TRANSPARENT, theme.muted.foreground, theme::RADIUS)
}

/// An organization's tile. The open one is `active`.
pub fn tile(active: bool) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        let (fill, ink) = if active || is_lit(status) {
            (theme.primary.base, theme.primary.foreground)
        } else {
            (theme.sidebar.accent.base, theme.neutral.foreground)
        };
        surface(fill, ink, theme::RADIUS_TILE)
    }
}

/// [`tile`] around an icon, which is a little fainter than letters at rest.
pub fn icon_tile(active: bool) -> impl Fn(&Theme, Status) -> Style {
    const REST: f32 = 0.7;

    move |theme, status| {
        let style = tile(active)(theme, status);
        if active || is_lit(status) {
            return style;
        }
        Style {
            text_color: theme.neutral.foreground.alpha(REST).into(),
            ..style
        }
    }
}

/// The tile that adds an organization.
pub fn add_tile(theme: &Theme, status: Status) -> Style {
    icon_tile(false)(theme, status)
}

/// A tile that a picture covers.
pub fn picture_tile(theme: &Theme, _status: Status) -> Style {
    surface(
        Color::TRANSPARENT,
        theme.neutral.foreground,
        theme::RADIUS_TILE,
    )
}

/// A reaction. `own` ones include the signed-in person's.
pub fn reaction(own: bool) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        let (base, ink, rest) = if own {
            let own = &theme.sidebar.primary;
            (own.base, own.foreground, theme::mark(theme))
        } else {
            let role = &theme.secondary;
            (role.base, role.foreground, role.border)
        };
        let lit = is_lit(status);
        let fill = if lit {
            theme.neutral.foreground.alpha(0.06).over(base)
        } else {
            base
        };
        let edge = if lit && !own { theme.input } else { rest };
        edged(surface(fill, ink, theme::RADIUS), edge)
    }
}

/// The button that adds a reaction.
pub fn add_reaction(theme: &Theme, status: Status) -> Style {
    reaction(false)(theme, status)
}

/// A post of a forum, to open. Only its edge lights up.
pub fn post(is_open: bool) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        let role = &theme.card;
        let edge = if is_open {
            theme::mark(theme)
        } else if is_lit(status) {
            theme.neutral.foreground.alpha(0.3)
        } else {
            role.border
        };
        edged(surface(role.base, role.foreground, theme::RADIUS), edge)
    }
}

/// A post that is not open anywhere.
pub fn closed_post(theme: &Theme, status: Status) -> Style {
    post(false)(theme, status)
}

/// The ring around the tile of a theme. The one in use is `active`.
pub fn swatch(active: bool) -> impl Fn(&Theme, Status) -> Style {
    ring(active, theme::RADIUS + 4.0)
}

/// The ring around the chip of a color, whose panel `is_open`.
pub fn color(is_open: bool) -> impl Fn(&Theme, Status) -> Style {
    ring(is_open, 18.0)
}

fn ring(active: bool, radius: f32) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        let edge = if active {
            theme::mark(theme)
        } else if is_lit(status) {
            theme.neutral.foreground.alpha(0.4)
        } else {
            Color::TRANSPARENT
        };
        let clear = surface(Color::TRANSPARENT, theme.neutral.foreground, 0.0);
        Style {
            border: border::rounded(radius).width(2).color(edge),
            ..clear
        }
    }
}

/// The name of a topic within a conversation.
pub fn topic(theme: &Theme, status: Status) -> Style {
    edged(quiet(theme, status), theme.secondary.border)
}

/// The bar that tells of new messages, below the header it hangs from. It is
/// the same under the pointer.
pub fn news_bar(theme: &Theme, _status: Status) -> Style {
    let mut style = surface(theme.primary.base, theme.primary.foreground, 0.0);
    style.border.radius = iced::border::bottom(theme::RADIUS);
    style
}

/// What can be done in that bar.
pub fn news(theme: &Theme, status: Status) -> Style {
    let ink = theme.primary.foreground;
    let strength = if is_lit(status) { 0.12 } else { 0.0 };
    surface(ink.alpha(strength), ink, theme::RADIUS)
}

fn is_lit(status: Status) -> bool {
    matches!(status, Status::Hovered | Status::Pressed)
}

/// The shade that keeps `ink` readable: the end it is not at.
fn away(ink: Color) -> Color {
    if ink.l > 0.5 {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

/// A filled surface that takes on a little of `shade` under the pointer.
fn solid(fill: Color, ink: Color, shade: Color, status: Status) -> Style {
    let (strength, opacity) = match status {
        Status::Active => (0.0, 1.0),
        Status::Hovered => (0.12, 1.0),
        Status::Pressed => (0.2, 1.0),
        Status::Disabled => (0.0, 0.5),
    };
    surface(
        shade.alpha(strength).over(fill).scale_alpha(opacity),
        ink.scale_alpha(opacity),
        theme::RADIUS,
    )
}

fn surface(fill: Color, ink: Color, radius: f32) -> Style {
    Style {
        background: Some(iced::Color::from(fill).into()),
        text_color: ink.into(),
        border: border::rounded(radius),
        ..Style::default()
    }
}

fn edged(style: Style, color: Color) -> Style {
    Style {
        border: style.border.width(1).color(color),
        ..style
    }
}
