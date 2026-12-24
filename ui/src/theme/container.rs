//! What content sits on.

use icedcn::core::{Border, Shadow};
use icedcn::theme::container::Style;
use icedcn::{Color, Palette};

use crate::component::{Presence, Rank, Tone};
use crate::theme::scheme::{Mode, Scheme, Tint};
use crate::theme::{backdrop, contrast, palette};
use crate::{Theme, theme};

/// What everything else sits on. Only the frame of the window has it, so that
/// a gradient runs once behind all panes.
pub fn window(theme: &Theme) -> Style {
    Style {
        background: Some(backdrop::window(theme)),
        ..Style::default()
    }
}

/// The bar above a page. The gradient goes on behind it.
pub fn bar(theme: &Theme) -> Style {
    fill(theme::bar(theme), 0.0)
}

/// A box that floats on the page or the sidebar.
pub fn card(theme: &Theme) -> Style {
    outlined(theme.card.base, &theme.card)
}

/// The card of a person over the window, which nothing shows through.
pub fn profile(theme: &Theme) -> Style {
    let mut style = card(theme);
    style.background = Some(theme.card.base.over(theme.neutral.base).into());
    style.shadow = Shadow {
        color: Color::BLACK.alpha(0.3),
        offset: iced::Vector::new(0.0, 8.0),
        blur_radius: 24.0,
    };
    style
}

/// What someone belongs to, among others of its kind.
pub fn chip(theme: &Theme) -> Style {
    fill(theme.neutral.foreground.alpha(0.08), 6.0)
}

/// A box inside a card, in the color of the page.
pub fn well(theme: &Theme) -> Style {
    outlined(theme.neutral.base, &theme.card)
}

/// A small panel over other content.
pub fn panel(theme: &Theme) -> Style {
    outlined(theme.popover.base, &theme.popover)
}

/// A [`panel`] that floats over messages, rounder than one that opens.
pub fn floating(theme: &Theme) -> Style {
    let mut style = panel(theme);
    style.border.radius = theme::RADIUS_PANEL.into();
    style
}

/// Nothing: what is behind shows through.
pub fn clear(_theme: &Theme) -> Style {
    Style::default()
}

/// The text of a message that is on its way.
pub fn sending(theme: &Theme) -> Style {
    Style {
        text_color: Some(theme.muted.foreground),
        ..Style::default()
    }
}

/// The text of a message that did not arrive.
pub fn failed(theme: &Theme) -> Style {
    Style {
        text_color: Some(theme.destructive.tint_text),
        ..Style::default()
    }
}

/// A word that marks what something is.
pub fn tag(theme: &Theme) -> Style {
    Style {
        text_color: Some(theme.primary.foreground),
        ..fill(theme.primary.base, 4.0)
    }
}

/// The bubble of a tooltip, with the color of the words in it.
pub fn hint(theme: &Theme) -> Style {
    Style {
        text_color: Some(theme.popover.foreground),
        ..panel(theme)
    }
}

/// The box of something that is on or off.
pub fn check(checked: bool) -> impl Fn(&Theme) -> Style {
    move |theme| {
        let (color, edge) = if checked {
            (theme.primary.base, theme.primary.base)
        } else {
            (Color::TRANSPARENT, theme.muted.foreground)
        };
        let mut style = fill(color, 5.0);
        style.border.width = 1.0;
        style.border.color = edge;
        style.text_color = Some(theme.primary.foreground);
        style
    }
}

/// The circle of something that is chosen or not, one of several.
pub fn choice(chosen: bool) -> impl Fn(&Theme) -> Style {
    move |theme| {
        let mut style = check(chosen)(theme);
        style.border.radius = 9.0.into();
        style
    }
}

/// The dot in the circle of what is chosen.
pub fn choice_dot(theme: &Theme) -> Style {
    fill(theme.primary.foreground, 4.0)
}

/// A round chip in a color to choose.
pub fn sample(tint: Tint) -> impl Fn(&Theme) -> Style {
    move |theme| colored(tint.color(), theme)
}

/// The chip of a color that there is not.
pub fn no_sample(theme: &Theme) -> Style {
    colored(theme.secondary.base, theme)
}

fn colored(color: Color, theme: &Theme) -> Style {
    let mut style = fill(color, PILL);
    style.border.width = 1.0;
    style.border.color = theme.neutral.foreground.alpha(0.3);
    style
}

/// The colors of a theme in the tile that shows it: its ground, and its accent
/// across the lower right corner. A gradient of its own tells enough without.
pub(crate) fn swatch(scheme: &Scheme) -> impl Fn(&Theme) -> Style + 'static {
    /// An accent that is closer to the ground than this is hard to see.
    const APART: f32 = 1.8;

    let (fill, ink) = if scheme.is_gradient() && !scheme.is_blended() {
        let ink = match scheme.mode {
            Mode::Light => Color::BLACK,
            Mode::Dark => Color::WHITE,
        };
        (backdrop::paint(scheme.window(), scheme.angle()), ink)
    } else {
        let ground = match scheme.window() {
            [first, last] => [*first, *last],
            _ => [scheme.page(); 2],
        };
        let (accent, ink) = scheme.primary();
        let is_apart = contrast::worst(accent, &ground) >= APART;
        // A line in the color of the text parts them where they are close.
        let line = if is_apart { accent } else { scheme.ink() };
        (backdrop::corner(ground, line, accent), ink)
    };
    move |theme| Style {
        background: Some(fill.clone()),
        text_color: Some(ink),
        border: Border {
            radius: theme::RADIUS.into(),
            width: 1.0,
            // Opaque, or it would show what is behind the tile.
            color: (theme.neutral.foreground.alpha(0.16)).over(theme.popover.base),
        },
        ..Style::default()
    }
}

/// The line below a tab. Only the open one has it.
pub fn tab(active: bool) -> impl Fn(&Theme) -> Style {
    move |theme| {
        let color = if active {
            theme::mark(theme)
        } else {
            Color::TRANSPARENT
        };
        fill(color, 0.0)
    }
}

/// All hues, for a slider to go through.
pub(crate) fn hues(_theme: &Theme) -> Style {
    const STOPS: u8 = 7;

    let hue = |step: u8| 360.0 * f32::from(step) / f32::from(STOPS);
    let colors: Vec<Color> = (0..=STOPS)
        .map(|step| Tint::new(hue(step), 0.8, 0.65).color())
        .collect();
    Style {
        background: Some(backdrop::paint(&colors, std::f32::consts::FRAC_PI_2)),
        border: Border {
            radius: PILL.into(),
            ..Border::default()
        },
        ..Style::default()
    }
}

/// A block of code, which can be in a message on its way that `is_dim`.
pub fn code(is_dim: bool) -> impl Fn(&Theme) -> Style {
    let left = if is_dim { palette::DIM } else { 1.0 };
    move |theme| Style {
        text_color: Some(theme.code.foreground.alpha(left)),
        ..outlined(theme.code.base, &theme.code)
    }
}

/// Behind the beginning of a post without pictures.
pub fn quiet(theme: &Theme) -> Style {
    fill(theme.muted.base, theme::RADIUS)
}

/// A mark on top of a picture, dark on any.
pub fn badge(_theme: &Theme) -> Style {
    Style {
        text_color: Some(Color::WHITE),
        ..fill(Color::BLACK.alpha(0.7), 6.0)
    }
}

/// Behind what a message says of a page that it links to.
pub fn embed(theme: &Theme) -> Style {
    fill(theme.card.base, 4.0)
}

/// The bar at the left of a preview or a card, in the color of this tone if it
/// has one.
pub fn embed_edge(tone: Option<Tone>) -> impl Fn(&Theme) -> Style {
    move |theme| {
        let color = tone.and_then(|tone| match tone {
            // The one for text is paler.
            Tone::Danger => Some(theme.destructive.base),
            _ => tone.color(theme),
        });
        let mut style = fill(color.unwrap_or(theme.card.border), 0.0);
        style.border.radius = iced::border::left(4.0).into();
        style
    }
}

/// Behind the words that say what went wrong.
pub fn error(theme: &Theme) -> Style {
    fill(theme.destructive.base.alpha(0.16), theme::RADIUS)
}

/// Behind a message that mentions the signed-in person.
pub fn mention(theme: &Theme) -> Style {
    fill(theme.warning.base.alpha(palette::CALL), 0.0)
}

/// The bar at the edge of a mention.
pub fn mention_edge(theme: &Theme) -> Style {
    fill(theme.warning.base, 0.0)
}

/// Behind a message while a reply to it is written.
pub fn answered(theme: &Theme) -> Style {
    fill(theme::answer(theme), 0.0)
}

/// The bar at the edge of that message.
pub fn answered_edge(theme: &Theme) -> Style {
    fill(theme::mark(theme), 0.0)
}

/// The strip along the top of a [`card`], within its outline, that says what
/// the card is for.
pub fn strip(theme: &Theme) -> Style {
    let mut style = fill(theme::strip(theme), 0.0);
    style.border.radius = iced::border::top(theme::RADIUS - 1.0).into();
    style
}

/// Behind a message that someone was led to.
pub fn found(theme: &Theme) -> Style {
    fill(theme.primary.base.alpha(0.16), 0.0)
}

/// The bar at the edge of that message.
pub fn found_edge(theme: &Theme) -> Style {
    fill(theme::mark(theme), 0.0)
}

/// Behind words that were searched for, with the color of the words.
pub(crate) fn matched(theme: &Theme) -> Style {
    Style {
        text_color: Some(theme.neutral.foreground),
        ..fill(theme::selection(theme).scale_alpha(0.78), 3.0)
    }
}

/// Behind a count that calls for attention, or a word that does.
pub fn alert(theme: &Theme) -> Style {
    Style {
        text_color: Some(theme.destructive.foreground),
        ..fill(theme.destructive.base, PILL)
    }
}

/// The disc behind a channel's icon at the start of a conversation.
pub fn emblem(theme: &Theme) -> Style {
    fill(theme.muted.base, PILL)
}

/// The dot before the title of what is unread.
pub fn unread(theme: &Theme) -> Style {
    fill(theme.sidebar.foreground, PILL)
}

/// What sets a round thing on a card apart from the one it overlaps.
pub fn card_ring(theme: &Theme) -> Style {
    fill(theme.card.base, PILL)
}

/// The tile behind the initials of a place without a picture.
pub fn monogram(theme: &Theme) -> Style {
    Style {
        text_color: Some(theme.neutral.foreground),
        ..fill(theme.muted.base, theme::RADIUS)
    }
}

/// The dot between a name and its description.
pub fn separator_dot(theme: &Theme) -> Style {
    fill(theme.muted.foreground.alpha(0.6), PILL)
}

/// The disc behind a person's initials, as opaque as `opacity`.
pub fn initials(id: i64, opacity: f32) -> impl Fn(&Theme) -> Style {
    move |theme| Style {
        text_color: Some(Color::WHITE.alpha(opacity)),
        ..fill(theme::peer_fill(theme, id).alpha(opacity), PILL)
    }
}

/// The band behind a person's picture on their card, in the color of their
/// rank, or else in their own.
pub fn band(id: i64, rank: Option<Rank>) -> impl Fn(&Theme) -> Style {
    move |theme| {
        let band = fill(
            rank.map_or_else(
                || theme::peer_fill(theme, id),
                |rank| theme::rank_fill(theme, rank),
            ),
            0.0,
        );
        let radius = icedcn::core::border::top(theme::RADIUS);
        Style {
            border: Border {
                radius,
                ..band.border
            },
            ..band
        }
    }
}

/// The mark that shows a presence: a full dot, or a ring when offline.
pub fn presence(presence: Presence) -> impl Fn(&Theme) -> Style {
    move |theme| match presence {
        Presence::Active => fill(theme.success.base, PILL),
        Presence::Idle => fill(theme.warning.base, PILL),
        Presence::Offline => Style {
            border: Border {
                radius: PILL.into(),
                width: 2.5,
                color: theme.muted.foreground,
            },
            ..Style::default()
        },
    }
}

/// What an avatar lies on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    Page,
    Card,
    Sidebar,
    /// The open row of the sidebar.
    Row,
}

/// A hole cut around a presence mark, in the color of what is behind it. Over
/// a gradient that is its middle, which is close enough for a thin ring.
pub fn cutout(ground: Ground) -> impl Fn(&Theme) -> Style {
    move |theme| {
        let behind = match ground {
            Ground::Page => theme.neutral.base,
            Ground::Card => theme.card.base.over(theme.neutral.base),
            Ground::Sidebar => theme.sidebar.background,
            Ground::Row => theme.sidebar.accent.base.over(theme.sidebar.background),
        };
        fill(behind, PILL)
    }
}

/// More than half the height of anything it rounds.
const PILL: f32 = 100.0;

fn fill(color: Color, radius: f32) -> Style {
    Style {
        background: Some(color.into()),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..Style::default()
    }
}

fn outlined(color: Color, role: &Palette) -> Style {
    let mut style = fill(color, theme::RADIUS);
    style.border.width = 1.0;
    style.border.color = role.border;
    style
}
