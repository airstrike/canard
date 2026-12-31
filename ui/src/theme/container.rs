//! Container styles.

use iced::border;
use icedcn::core::{Border, Shadow};
use icedcn::theme::container::Style;
use icedcn::{Color, Palette};

use crate::component::{Presence, Rank, Tone};
use crate::theme::scheme::{Mode, Scheme, Tint};
use crate::theme::{backdrop, contrast, palette};
use crate::{Theme, theme};

/// The background of the whole window. Only the window's frame uses it, so that
/// a gradient spans all panes.
pub fn window(theme: &Theme) -> Style {
    Style {
        background: Some(backdrop::window(theme)),
        ..Style::default()
    }
}

/// The header bar above a page. A gradient of the window continues behind it.
pub fn bar(theme: &Theme) -> Style {
    fill(theme::bar(theme), 0.0)
}

/// A card on the page, such as a post in a forum.
pub fn card(theme: &Theme) -> Style {
    outlined(theme.card.base, &theme.card)
}

/// The account and composer cards share one opaque tint, even across panes.
pub(crate) fn dock(theme: &Theme) -> Style {
    outlined(dock_fill(theme), &theme.card)
}

fn dock_fill(theme: &Theme) -> Color {
    theme.card.base.over(backdrop::page_bottom(theme))
}

/// A continuous surface under the account, rail and composer.
pub fn footer(theme: &Theme) -> Style {
    fill(theme.card.base.over(theme.neutral.base), 0.0)
}

/// The profile card that floats over the window. It is opaque.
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

/// The chip of a user group on a profile card.
pub fn chip(theme: &Theme) -> Style {
    fill(theme.neutral.foreground.alpha(0.08), 6.0)
}

/// A box inside a card, in the color of the page, such as an attachment in the
/// composer.
pub fn inset(theme: &Theme) -> Style {
    outlined(theme.neutral.base, &theme.card)
}

/// The same background as a conversation, framed inside Settings.
pub(crate) fn preview(theme: &Theme) -> Style {
    Style {
        background: Some(backdrop::under(theme, backdrop::page_overlay(theme))),
        ..inset(theme)
    }
}

/// A small panel over other content, such as the remove button on an
/// attachment.
pub fn panel(theme: &Theme) -> Style {
    outlined(theme.popover.base, &theme.popover)
}

/// A [`panel`] that floats over messages, with a larger corner radius.
pub fn floating(theme: &Theme) -> Style {
    let mut style = panel(theme);
    style.border.radius = theme::RADIUS_PANEL.into();
    style
}

/// No background.
pub fn clear(_theme: &Theme) -> Style {
    Style::default()
}

/// The text color of a message that is still being sent.
pub fn sending(theme: &Theme) -> Style {
    Style {
        text_color: Some(theme.muted.foreground),
        ..Style::default()
    }
}

/// The text color of a message that failed to send.
pub fn failed(theme: &Theme) -> Style {
    Style {
        text_color: Some(theme.destructive.tint_text),
        ..Style::default()
    }
}

/// A small label next to a name, such as "APP".
pub fn tag(theme: &Theme) -> Style {
    Style {
        text_color: Some(theme.primary.foreground),
        ..fill(theme.primary.base, 4.0)
    }
}

/// A tooltip, with its text color.
pub fn hint(theme: &Theme) -> Style {
    Style {
        text_color: Some(theme.popover.foreground),
        ..panel(theme)
    }
}

/// The checkbox of a menu item.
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

/// The radio button of a menu item.
pub fn choice(chosen: bool) -> impl Fn(&Theme) -> Style {
    move |theme| {
        let mut style = check(chosen)(theme);
        style.border.radius = 9.0.into();
        style
    }
}

/// The dot in the radio button that is selected.
pub fn choice_dot(theme: &Theme) -> Style {
    fill(theme.primary.foreground, 4.0)
}

/// A round chip in a color that the user can change.
pub fn sample(tint: Tint) -> impl Fn(&Theme) -> Style {
    move |theme| colored(tint.color(), theme)
}

/// The chip for a color that isn't set.
pub fn no_sample(theme: &Theme) -> Style {
    colored(theme.secondary.base, theme)
}

fn colored(color: Color, theme: &Theme) -> Style {
    let mut style = fill(color, PILL);
    style.border.width = 1.0;
    style.border.color = theme.neutral.foreground.alpha(0.3);
    style
}

/// The tile of a theme in the settings: its background, and its text color for
/// the check mark. The border has the hue of the background, but is lighter in a
/// dark theme and darker in a light one. [`accent`] goes on top.
pub(crate) fn swatch(scheme: &Scheme) -> impl Fn(&Theme) -> Style + 'static {
    /// How much lighter or darker the border is, and how much more colorful.
    const STEP: f32 = 0.16;
    const VIVID: f32 = 1.5;

    let fill = if scheme.is_gradient() {
        backdrop::paint(scheme.window(), scheme.angle())
    } else {
        scheme.page().into()
    };
    let text = scheme.text();
    let ground = if scheme.is_gradient() {
        backdrop::middle(scheme.window())
    } else {
        scheme.page()
    };
    let edge = Color {
        l: match scheme.mode {
            Mode::Dark => ground.l + STEP,
            Mode::Light => ground.l - STEP,
        },
        c: ground.c * VIVID,
        ..ground
    };
    move |_| Style {
        background: Some(fill.clone()),
        text_color: Some(text),
        border: Border {
            radius: theme::RADIUS.into(),
            width: 1.0,
            color: edge,
        },
        ..Style::default()
    }
}

/// The accent color of a theme, for the lower right corner of its [`swatch`].
pub(crate) fn accent(scheme: &Scheme) -> impl Fn(&Theme) -> Style + 'static {
    /// The minimum contrast between the accent and the background. Below it the
    /// accent is hard to see.
    const APART: f32 = 1.8;

    let ground = match scheme.window() {
        [.., last] if scheme.is_gradient() => *last,
        _ => scheme.page(),
    };
    let (accent, _) = scheme.primary();
    let is_apart = contrast::ratio(accent, ground) >= APART;
    // Where the two are too close, a line in the text color separates them.
    let line = if is_apart { accent } else { scheme.text() };
    let fill = backdrop::corner(line, accent);
    move |_| Style {
        background: Some(fill.clone()),
        border: Border {
            // The tile's border is 1 pixel wide.
            radius: border::bottom_right(theme::RADIUS - 1.0).into(),
            ..Border::default()
        },
        ..Style::default()
    }
}

/// The line below a tab. Only the selected tab has it.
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

/// All hues from left to right, for the strip behind the hue slider.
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

/// A code block. `is_dim` while its message is still being sent.
pub fn code(is_dim: bool) -> impl Fn(&Theme) -> Style {
    let left = if is_dim { palette::DIM } else { 1.0 };
    move |theme| Style {
        text_color: Some(theme.code.foreground.alpha(left)),
        ..outlined(theme.code.base, &theme.code)
    }
}

/// The background of the text preview of a post without pictures.
pub fn excerpt(theme: &Theme) -> Style {
    fill(theme.muted.base, theme::RADIUS)
}

/// A label on top of a picture, such as "GIF". Dark in every theme.
pub fn badge(_theme: &Theme) -> Style {
    Style {
        text_color: Some(Color::WHITE),
        ..fill(Color::BLACK.alpha(0.7), 6.0)
    }
}

/// The background of a link preview or a message card.
pub fn embed(theme: &Theme) -> Style {
    fill(theme.card.base, 4.0)
}

/// The bar at the left edge of a link preview or a message card, in the color
/// of `tone` if there is one.
pub fn embed_edge(tone: Option<Tone>) -> impl Fn(&Theme) -> Style {
    move |theme| {
        let color = tone.and_then(|tone| match tone {
            // The color that this tone has for text is paler.
            Tone::Danger => Some(theme.destructive.base),
            _ => tone.color(theme),
        });
        let mut style = fill(color.unwrap_or(theme.card.border), 0.0);
        style.border.radius = iced::border::left(4.0).into();
        style
    }
}

/// The background of an error notice.
pub fn error(theme: &Theme) -> Style {
    fill(theme.destructive.base.alpha(0.16), theme::RADIUS)
}

/// The background of a message that mentions the signed-in user.
pub fn mention(theme: &Theme) -> Style {
    fill(theme.warning.base.alpha(theme::mention::HIGHLIGHT), 0.0)
}

/// The bar at the left edge of a message that mentions the signed-in user.
pub fn mention_edge(theme: &Theme) -> Style {
    fill(theme.warning.base, 0.0)
}

/// The background of the message that the user is replying to.
pub fn reply(theme: &Theme) -> Style {
    fill(theme::reply(theme), 0.0)
}

/// The bar at the left edge of the message that the user is replying to.
pub fn reply_edge(theme: &Theme) -> Style {
    fill(theme::mark(theme), 0.0)
}

/// The bar along the top of a [`card`], inside its border, such as "Replying
/// to" above the composer.
pub fn strip(theme: &Theme) -> Style {
    let mut style = fill(theme::strip(theme), 0.0);
    style.border.radius = iced::border::top(theme::RADIUS - 1.0).into();
    style
}

/// The background of the message that the app has just jumped to.
pub fn target(theme: &Theme) -> Style {
    fill(theme.primary.base.alpha(0.16), 0.0)
}

/// The bar at the left edge of the message that the app has just jumped to.
pub fn target_edge(theme: &Theme) -> Style {
    fill(theme::mark(theme), 0.0)
}

/// The background and the text color of a match in the search results.
pub(crate) fn matched(theme: &Theme) -> Style {
    Style {
        text_color: Some(theme.neutral.foreground),
        ..fill(theme.marks.color.scale_alpha(0.78), 3.0)
    }
}

/// The red badge of a count of unread mentions, and of the "NEW" tag.
pub fn alert(theme: &Theme) -> Style {
    Style {
        text_color: Some(theme.destructive.foreground),
        ..fill(theme.destructive.base, PILL)
    }
}

/// The gray badge with the number of unread messages, none of which mentions
/// the user.
pub fn count(theme: &Theme) -> Style {
    let color = theme.neutral.foreground;
    Style {
        text_color: Some(color),
        ..fill(color.alpha(0.14), PILL)
    }
}

/// The round background of the icon at the start of a conversation, and of the
/// "+N" after the avatars of a thread.
pub fn emblem(theme: &Theme) -> Style {
    fill(theme.muted.base, PILL)
}

/// The dot before the title of an unread post or thread.
pub fn unread(theme: &Theme) -> Style {
    fill(theme.sidebar.foreground, PILL)
}

/// The ring that separates overlapping avatars on a card, in the card's color.
pub fn card_ring(theme: &Theme) -> Style {
    fill(theme.card.base, PILL)
}

/// The tile with the initials of an organization that has no picture, or with
/// the number of a sign-in step.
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

/// The round background of a person's initials, with this `opacity`.
pub fn initials(id: i64, opacity: f32) -> impl Fn(&Theme) -> Style {
    move |theme| Style {
        text_color: Some(Color::WHITE.alpha(opacity)),
        ..fill(theme::peer_fill(theme, id).alpha(opacity), PILL)
    }
}

/// The band behind the avatar on a profile card, in the color of the person's
/// rank, or else in the person's own color.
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

/// The presence indicator: a filled dot, or a ring for offline.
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

/// The background that an avatar is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    Page,
    Card,
    Account,
    Sidebar,
    /// The selected row of the sidebar.
    Row,
}

/// The ring around a presence indicator or a badge, in the color of the
/// background. Over a gradient it has the gradient's middle color, which is
/// close enough for a thin ring.
pub fn cutout(ground: Ground) -> impl Fn(&Theme) -> Style {
    move |theme| {
        let behind = match ground {
            Ground::Page => theme.neutral.base,
            Ground::Card => theme.card.base.over(theme.neutral.base),
            Ground::Account => dock_fill(theme),
            Ground::Sidebar => theme.sidebar.background,
            Ground::Row => theme.sidebar.accent.base.over(theme.sidebar.background),
        };
        fill(behind, PILL)
    }
}

/// More than half the height of any element that uses it, so the ends are fully
/// round.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::scheme::Family;

    #[test]
    fn the_dock_and_presence_ring_use_the_opaque_composer_color() {
        for source in Family::ALL.into_iter().flat_map(Family::schemes) {
            for gradient in [false, true] {
                let scheme = source.clone().with_gradient(gradient);
                let theme = Theme::from(&scheme);
                let page = scheme.grounds().page;
                let behind = if scheme.angle() == backdrop::Direction::Down.angle() {
                    *page.last().unwrap()
                } else {
                    page[page.len() / 2]
                };
                assert_eq!(backdrop::page_bottom(&theme), behind);
                let color = theme.card.base.over(behind);
                let bar = dock(&theme);
                assert_eq!(color.a, 1.0);
                assert_eq!(bar.background, Some(color.into()), "{}", scheme.id);
                assert_eq!(bar.border, card(&theme).border);
                assert_eq!(cutout(Ground::Account)(&theme).background, bar.background);
            }
        }
    }
}
