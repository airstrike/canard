//! Button styles.

use iced::border;
use iced::widget::button::{Status, Style};
use icedcn::Color;

use crate::theme::contrast;
use crate::theme::scheme::{HOVER, Mode};
use crate::{Theme, theme};

/// The opacity of the text color in the background of the selected [`section`].
const SELECTED: f32 = 0.12;

/// The main action of a form.
pub fn primary(theme: &Theme, status: Status) -> Style {
    let role = &theme.primary;
    solid(
        role.base,
        role.foreground,
        contrast(role.foreground),
        status,
    )
}

/// The secondary button, next to a primary one.
pub fn secondary(theme: &Theme, status: Status) -> Style {
    let color = theme.neutral.foreground;
    solid(theme.muted.base, color, color, status)
}

/// The [`secondary`] button when it floats over other content, which must not
/// show through.
pub fn floating(theme: &Theme, status: Status) -> Style {
    let color = theme.neutral.foreground;
    let fill = theme.muted.base.over(theme.popover.base);
    solid(fill, color, color, status)
}

/// An action that signs out or destroys something.
pub fn danger(theme: &Theme, status: Status) -> Style {
    let role = &theme.destructive;
    solid(
        role.base,
        role.foreground,
        contrast(role.foreground),
        status,
    )
}

/// A tab, which shows only its name. The selected one is `active`.
pub fn tab(active: bool) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        let color = if active {
            theme.sidebar.foreground
        } else if is_hovered(status) {
            theme.neutral.foreground
        } else {
            theme.muted.foreground
        };
        surface(Color::TRANSPARENT, color, theme::RADIUS)
    }
}

/// A menu beside other fields, with the same outline as a text entry.
pub(crate) fn choice(theme: &Theme, status: Status) -> Style {
    let edge = if is_hovered(status) {
        theme.input
    } else {
        theme.card.border
    };
    let fill = theme.neutral.base;
    edged(surface(fill, theme.neutral.foreground, theme::RADIUS), edge)
}

/// The round icon button at the end of a row in a list of people.
pub fn round(theme: &Theme, status: Status) -> Style {
    let color = theme.neutral.foreground;
    let (strength, color) = if is_hovered(status) {
        (SELECTED, color)
    } else {
        (0.06, theme.muted.foreground)
    };
    surface(theme.neutral.foreground.alpha(strength), color, 100.0)
}

/// The x in the "Replying to" and "Editing message" bar. On hover it is a disc
/// in the text color.
pub fn dismiss(theme: &Theme, status: Status) -> Style {
    let (fill, color) = if is_hovered(status) {
        (theme.neutral.foreground, theme.neutral.base)
    } else {
        (Color::TRANSPARENT, theme.muted.foreground)
    };
    surface(fill, color, 100.0)
}

/// The button that shows a new version is available.
pub fn update(theme: &Theme, status: Status) -> Style {
    let color = theme.success.base;
    let strength = if is_hovered(status) { 0.28 } else { 0.18 };
    surface(color.alpha(strength), color, 100.0)
}

/// The round menu button on the colored band of a profile card.
pub fn overlay(_theme: &Theme, status: Status) -> Style {
    let strength = if is_hovered(status) { 0.55 } else { 0.35 };
    surface(Color::BLACK.alpha(strength), Color::WHITE, 100.0)
}

/// A button that only has a background on hover and press.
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

/// Back, Forward and channel links in Recent and Feed.
pub(crate) fn navigation(theme: &Theme, status: Status) -> Style {
    let color = match status {
        Status::Hovered | Status::Pressed => theme.sidebar.foreground,
        Status::Active => theme.muted.foreground,
        Status::Disabled => theme.muted.foreground.alpha(0.38),
    };
    Style {
        text_color: color.into(),
        ..quiet(theme, status)
    }
}

/// The channel and topic above a group of messages in Feed, filled with the
/// color of the channel.
pub(crate) fn source(color: [u8; 3]) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        let fill = theme::channel::Fill::new(theme, color);
        let ground = match status {
            Status::Active | Status::Disabled => fill.rest,
            Status::Hovered => fill.hovered,
            Status::Pressed => fill.pressed,
        };
        surface(ground, theme.neutral.foreground, theme::RADIUS)
    }
}

/// The link to the channel inside a [`source`] button.
pub(crate) fn link(color: [u8; 3]) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| match status {
        Status::Hovered | Status::Pressed => navigation(theme, status),
        Status::Active | Status::Disabled => Style {
            text_color: theme::channel::Fill::new(theme, color).name.into(),
            ..navigation(theme, status)
        },
    }
}

/// A round button that only has a background on hover and press.
pub fn disc(theme: &Theme, status: Status) -> Style {
    let style = quiet(theme, status);
    Style {
        border: style.border.rounded(100.0),
        ..style
    }
}

/// A button without a background, which only shows its content.
pub fn bare(theme: &Theme, _status: Status) -> Style {
    surface(Color::TRANSPARENT, theme.neutral.foreground, theme::RADIUS)
}

/// A row of the sidebar or of the direct messages. The open one is `active`.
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

/// A row to select in a dialog or a floating panel, such as a section of the
/// settings. The selected one is `active`.
///
/// It doesn't use the sidebar's color for a selected [`row`], which is chosen
/// to fit the sidebar. A panel is lighter, so in the dark themes that color
/// would hardly show.
pub fn section(active: bool) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        if active {
            surface(section_fill(theme), theme.neutral.foreground, theme::RADIUS)
        } else {
            quiet(theme, status)
        }
    }
}

/// The semi-transparent background of the selected [`section`].
pub(super) fn section_fill(theme: &Theme) -> Color {
    let color = theme.neutral.foreground;
    Color {
        // A strong accent, once blended in, could be as light as the panel.
        c: color.c.min(0.05),
        ..color
    }
    .alpha(SELECTED)
}

/// An item of a menu. Selecting it with the keyboard looks like hovering it.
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
        let color = if is_danger {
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
        surface(fill, color, theme::RADIUS)
    }
}

/// A small text button, such as "Retry" below a message that failed to send.
pub fn text(theme: &Theme, status: Status) -> Style {
    let color = match status {
        Status::Active => theme.primary.tint_text,
        Status::Hovered | Status::Pressed => theme.neutral.foreground,
        Status::Disabled => theme.muted.foreground.alpha(0.6),
    };
    surface(Color::TRANSPARENT, color, theme::RADIUS)
}

/// The heading of a section in the sidebar, which has no background.
pub fn heading(theme: &Theme, _status: Status) -> Style {
    surface(Color::TRANSPARENT, theme.muted.foreground, theme::RADIUS)
}

/// An organization's tile. The open one is `active`.
pub fn tile(active: bool) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        let (fill, color) = if active || is_hovered(status) {
            (theme.primary.base, theme.primary.foreground)
        } else {
            (theme.sidebar.accent.base, theme.neutral.foreground)
        };
        surface(fill, color, theme::RADIUS_TILE)
    }
}

/// [`tile`] around an icon. The icon is a little fainter than initials when the
/// tile is neither hovered nor active.
pub fn icon_tile(active: bool) -> impl Fn(&Theme, Status) -> Style {
    const REST: f32 = 0.7;

    move |theme, status| {
        let style = tile(active)(theme, status);
        if active || is_hovered(status) {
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

/// A tile that is covered by a picture.
pub fn picture_tile(theme: &Theme, _status: Status) -> Style {
    surface(
        Color::TRANSPARENT,
        theme.neutral.foreground,
        theme::RADIUS_TILE,
    )
}

/// A reaction to a message. `own` means that the signed-in user reacted with
/// it.
pub fn reaction(own: bool) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        let (base, color, rest) = if own {
            let own = &theme.sidebar.primary;
            (own.base, own.foreground, theme::mark(theme))
        } else {
            let role = &theme.secondary;
            (role.base, role.foreground, role.border)
        };
        let is_hovered = is_hovered(status);
        let fill = if is_hovered {
            theme.neutral.foreground.alpha(0.06).over(base)
        } else {
            base
        };
        let edge = if is_hovered && !own {
            theme.input
        } else {
            rest
        };
        edged(surface(fill, color, theme::RADIUS), edge)
    }
}

/// The button that adds a reaction.
pub fn add_reaction(theme: &Theme, status: Status) -> Style {
    reaction(false)(theme, status)
}

/// A card of a post or a thread. Hovering it only changes its border.
pub fn post(is_open: bool) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        let role = &theme.card;
        let edge = if is_open {
            theme::mark(theme)
        } else if is_hovered(status) {
            theme.neutral.foreground.alpha(0.3)
        } else {
            role.border
        };
        edged(surface(role.base, role.foreground, theme::RADIUS), edge)
    }
}

/// A [`post`] that isn't open, and a search result.
pub fn closed_post(theme: &Theme, status: Status) -> Style {
    post(false)(theme, status)
}

/// The ring around the tile of a theme in the settings. The selected theme is
/// `active`.
pub fn swatch(active: bool) -> impl Fn(&Theme, Status) -> Style {
    ring(active, theme::RADIUS + 4.0)
}

/// The ring around the round chip of a color. `is_open` while its color picker
/// is open.
pub fn color(is_open: bool) -> impl Fn(&Theme, Status) -> Style {
    ring(is_open, 18.0)
}

fn ring(active: bool, radius: f32) -> impl Fn(&Theme, Status) -> Style {
    move |theme, status| {
        let edge = if active {
            theme::mark(theme)
        } else if is_hovered(status) {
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

/// The button with the name of a topic, in a conversation and in the composer.
pub fn topic(theme: &Theme, status: Status) -> Style {
    edged(quiet(theme, status), theme.secondary.border)
}

/// The bar with the number of new messages, below the header of a conversation.
/// It doesn't change on hover.
pub fn notice_bar(theme: &Theme, _status: Status) -> Style {
    let mut style = surface(theme.primary.base, theme.primary.foreground, 0.0);
    style.border.radius = iced::border::bottom(theme::RADIUS);
    style
}

/// The button in the bar with the number of new messages, such as "Mark as
/// Read".
pub fn notice(theme: &Theme, status: Status) -> Style {
    let color = theme.primary.foreground;
    let strength = if is_hovered(status) { 0.12 } else { 0.0 };
    surface(color.alpha(strength), color, theme::RADIUS)
}

fn is_hovered(status: Status) -> bool {
    matches!(status, Status::Hovered | Status::Pressed)
}

/// Black or white, whichever is further from `color`. Shading a background with
/// it keeps `color` readable.
fn contrast(color: Color) -> Color {
    if color.l > 0.5 {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

/// A filled button that is mixed with a little of `shade` on hover. If `shade` is
/// too close to the `fill` to be seen, the text color is used instead, as long as
/// the text stays readable.
fn solid(fill: Color, color: Color, shade: Color, status: Status) -> Style {
    let is_faint = (shade.l - fill.l).abs() < 0.3;
    let is_readable = contrast::ratio(color, color.alpha(0.2).over(fill)) >= 4.5;
    let shade = if is_faint && is_readable {
        color
    } else {
        shade
    };
    let (strength, opacity) = match status {
        Status::Active => (0.0, 1.0),
        Status::Hovered => (0.12, 1.0),
        Status::Pressed => (0.2, 1.0),
        Status::Disabled => (0.0, 0.5),
    };
    surface(
        shade.alpha(strength).over(fill).scale_alpha(opacity),
        color.scale_alpha(opacity),
        theme::RADIUS,
    )
}

fn surface(fill: Color, color: Color, radius: f32) -> Style {
    Style {
        background: Some(iced::Color::from(fill).into()),
        text_color: color.into(),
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
