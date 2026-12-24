//! The dropdown menu that the whole app uses.

use std::borrow::Cow;
use std::rc::Rc;

use iced::widget::Text;
use iced::{Event, mouse};
use icedcn::Weight;
use icedcn::widget::button::widget::{self, Status, StyleFn};
use icedcn::widget::dropdown_menu::{Align, dropdown_menu};
use icedcn::widget::popover::Signal;
use icedcn::widget::signal::{self, Press};

use super::button::Button;
use super::emoji::{self, Symbol};
use super::fleeting::fleeting;
use super::listener::{Reception, is_focus_change, listener};
use super::tooltip::{Side, tooltip};
use super::{Tone, View, button, column, container, divider, glyph, row, text};
use crate::{Center, Element, Fill, Shrink, Theme, Widget, icon, layout, padding, theme};

/// The minimum width of a menu.
const LEAST: f32 = 188.0;
/// The space between the edge of a menu and its items.
const INSET: f32 = 4.0;
/// The maximum width of an item's text. Longer text is cut off.
const LABEL_MOST: f32 = 240.0;

/// An item of a menu.
#[derive(Clone)]
pub struct Item<'a, Message> {
    content: Content<'a, Message>,
    /// A second line in small text below the label.
    detail: Option<Cow<'a, str>>,
    mark: Option<Mark>,
    is_danger: bool,
}

#[derive(Clone)]
enum Content<'a, Message> {
    Action {
        icon: Option<fn() -> Text<'a, Theme>>,
        label: Cow<'a, str>,
        on_select: Message,
    },
    /// A submenu, which opens beside the item.
    Submenu {
        icon: fn() -> Text<'a, Theme>,
        label: Cow<'a, str>,
        groups: Vec<Vec<Item<'a, Message>>>,
    },
    /// Text that can't be pressed.
    Note(Cow<'a, str>),
    /// A row of emoji.
    Emoji(Vec<(Symbol<'a>, Message)>),
}

/// The control at the end of an item.
#[derive(Debug, Clone, Copy)]
enum Mark {
    /// A checkbox.
    Check(bool),
    /// A radio button.
    Choice(bool),
}

/// An item with an icon that publishes `on_select`.
pub fn item<'a, Message>(
    icon: fn() -> Text<'a, Theme>,
    label: impl Into<Cow<'a, str>>,
    on_select: Message,
) -> Item<'a, Message> {
    Item::new(Content::Action {
        icon: Some(icon),
        label: label.into(),
        on_select,
    })
}

/// An item without an icon, for a menu where no item has one.
pub fn plain<'a, Message>(label: impl Into<Cow<'a, str>>, on_select: Message) -> Item<'a, Message> {
    Item::new(Content::Action {
        icon: None,
        label: label.into(),
        on_select,
    })
}

/// An item that opens a submenu with these `groups` beside it.
pub fn submenu<'a, Message>(
    icon: fn() -> Text<'a, Theme>,
    label: impl Into<Cow<'a, str>>,
    groups: Vec<Vec<Item<'a, Message>>>,
) -> Item<'a, Message> {
    Item::new(Content::Submenu {
        icon,
        label: label.into(),
        groups,
    })
}

/// Text in a menu that can't be pressed.
pub fn note<'a, Message>(words: impl Into<Cow<'a, str>>) -> Item<'a, Message> {
    Item::new(Content::Note(words.into()))
}

/// A row of emoji. Pressing one publishes its message, but doesn't close the
/// menu.
pub fn emoji<'a, Message>(
    choices: impl IntoIterator<Item = (Symbol<'a>, Message)>,
) -> Item<'a, Message> {
    Item::new(Content::Emoji(choices.into_iter().collect()))
}

impl<'a, Message> Item<'a, Message> {
    fn new(content: Content<'a, Message>) -> Self {
        Self {
            content,
            detail: None,
            mark: None,
            is_danger: false,
        }
    }

    /// Convert the message of the item with `f`.
    pub fn map<B>(self, f: impl Fn(Message) -> B) -> Item<'a, B> {
        self.convert(&f)
    }

    fn convert<B>(self, f: &dyn Fn(Message) -> B) -> Item<'a, B> {
        let content = match self.content {
            Content::Action {
                icon,
                label,
                on_select,
            } => Content::Action {
                icon,
                label,
                on_select: f(on_select),
            },
            Content::Submenu {
                icon,
                label,
                groups,
            } => {
                let groups = groups.into_iter().map(|group| {
                    let items = group.into_iter();
                    items.map(|item| item.convert(f)).collect()
                });
                Content::Submenu {
                    icon,
                    label,
                    groups: groups.collect(),
                }
            }
            Content::Note(words) => Content::Note(words),
            Content::Emoji(choices) => {
                let choices = choices.into_iter();
                Content::Emoji(
                    choices
                        .map(|(emoji, message)| (emoji, f(message)))
                        .collect(),
                )
            }
        };
        Item {
            content,
            detail: self.detail,
            mark: self.mark,
            is_danger: self.is_danger,
        }
    }

    /// Show a second line in small text below the label.
    pub fn detail(mut self, detail: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.detail = detail.map(Into::into);
        self
    }

    /// Show a checkbox at the end of the item.
    pub fn checked(mut self, checked: bool) -> Self {
        self.mark = Some(Mark::Check(checked));
        self
    }

    /// Show a radio button at the end of the item. It is filled if this is the
    /// `chosen` item of its group.
    pub fn chosen(mut self, chosen: bool) -> Self {
        self.mark = Some(Mark::Choice(chosen));
        self
    }

    /// Style the item as a warning, since it signs out or deletes something.
    pub fn danger(mut self) -> Self {
        self.is_danger = true;
        self
    }
}

impl<'a, Message: Clone + 'static> Item<'a, Message> {
    fn view(self) -> View<'a, Message> {
        let (icon, label, on_select) = match self.content {
            Content::Action {
                icon,
                label,
                on_select,
            } => (icon, label, on_select),
            Content::Submenu {
                icon,
                label,
                groups,
            } => {
                // The submenu item of icedcn already has some of the padding.
                let trigger = line(Some(icon), label, self.detail, None, theme::MENU_ITEM - 8.0);
                let trigger = container(trigger).padding(padding::horizontal(2));
                let groups = View::from(items(&groups));
                return icedcn::widget::menu::sub(View::from(trigger), [groups]).into();
            }
            Content::Note(words) => {
                let words = text::role(words, theme::TEXT_LABEL, Weight::Normal, Tone::Muted);
                let words = container(words).width(Fill.max(LABEL_MOST));
                return container(words).padding([6, 8]).width(Fill).into();
            }
            Content::Emoji(choices) => return emoji_row(choices),
        };
        let content = line(icon, label, self.detail, self.mark, theme::MENU_ITEM);
        let look = theme::button::menu_item(self.is_danger);
        let style: StyleFn<'a, Theme> = Box::new(move |theme, status| {
            // An item that is focused with the arrow keys looks like a hovered
            // one.
            let status = match status {
                Status::Focused { .. } => Status::Hovered,
                status => status,
            };
            look(theme, status.into()).into()
        });
        let item = widget::Button::new(Element::from(content))
            .padding(padding::horizontal(8))
            .width(Fill)
            .translate(false)
            .on_press(on_select)
            .style(style);
        let item = signal::marker(item.boxed(), Signal::Close, Press::Captured);
        View::from(item.boxed())
    }
}

/// The content of an item, at least `height` high.
fn line<'a, Message: Clone + 'static>(
    icon: Option<fn() -> Text<'a, Theme>>,
    label: Cow<'a, str>,
    detail: Option<Cow<'a, str>>,
    mark: Option<Mark>,
    height: f32,
) -> Element<'a, Message> {
    /// How much higher an item with a second line is.
    const DETAIL: f32 = 14.0;

    let height = detail.as_ref().map_or(height, |_| height + DETAIL);
    let label = text::role(label, theme::TEXT_LABEL, Weight::Medium, Tone::Inherit);
    let label = container(text::snug(label)).width(Shrink.max(LABEL_MOST));
    let detail = detail.map(|words| {
        let words = text::role(words, theme::TEXT_TINY, Weight::Normal, Tone::Muted);
        View::from(container(text::snug(words)).width(Shrink.max(LABEL_MOST)))
    });
    let words = column([View::from(label)].into_iter().chain(detail));
    let icon = icon.map(|icon| glyph(icon()).size(16.0).tone(Tone::Inherit).into());
    let parts = icon
        .into_iter()
        .chain([container(words).width(Fill).into()]);
    let mark = mark.map(|mark| match mark {
        Mark::Check(checked) => check(checked),
        Mark::Choice(chosen) => choice(chosen),
    });
    let content = row(parts.chain(mark))
        .spacing(8)
        .align_y(Center)
        .width(Fill);
    container(content).center_y(height).width(Fill).into()
}

fn emoji_row<'a, Message: Clone + 'static>(
    choices: Vec<(Symbol<'a>, Message)>,
) -> View<'a, Message> {
    const SIDE: f32 = 36.0;

    let choices = choices.into_iter().map(|(symbol, on_press)| {
        let choice = button::square(symbol.view(emoji::Size::Quick), SIDE).on_press(on_press);
        View::from(layout::center_x(choice))
    });
    row(choices).width(Fill).into()
}

/// A checkbox.
pub(super) fn check<'a, Message: 'a>(checked: bool) -> View<'a, Message> {
    const BOX: f32 = 18.0;

    let mark: View<'a, Message> = if checked {
        glyph(icon::check()).size(14.0).tone(Tone::Inherit).into()
    } else {
        layout::space().into()
    };
    container(mark)
        .center(BOX)
        .style(theme::container::check(checked))
        .into()
}

/// A radio button.
fn choice<'a, Message: 'a>(chosen: bool) -> View<'a, Message> {
    const CIRCLE: f32 = 18.0;
    const DOT: f32 = 8.0;

    let dot: View<'a, Message> = if chosen {
        container(layout::space().width(DOT).height(DOT))
            .style(theme::container::choice_dot)
            .into()
    } else {
        layout::space().into()
    };
    container(dot)
        .center(CIRCLE)
        .style(theme::container::choice(chosen))
        .into()
}

/// A button with a menu below it. `trigger` builds the button, and gets whether
/// the menu is open. `groups` are the items, with a divider between the groups.
/// The menu closes on Escape, on a press outside and when an item is chosen.
pub fn menu<'a, Message: Clone + 'static>(
    trigger: impl Fn(bool) -> Button<'a, Message> + 'a,
    groups: Vec<Vec<Item<'a, Message>>>,
) -> Element<'a, Message> {
    below(move |is_open| trigger(is_open).into(), groups)
}

/// A [`menu`] whose button has a tooltip.
pub(super) fn hinted<'a, Message: Clone + 'static>(
    trigger: impl Fn(bool) -> Button<'a, Message> + 'a,
    words: &'a str,
    groups: Vec<Vec<Item<'a, Message>>>,
) -> Element<'a, Message> {
    // The tooltip has to be inside the trigger of the menu. The two widgets
    // with overlays don't work when they are nested the other way around.
    let trigger = move |is_open| tooltip(trigger(is_open), Side::Bottom, words).into();
    below(trigger, groups)
}

fn below<'a, Message: Clone + 'static>(
    trigger: impl Fn(bool) -> View<'a, Message> + 'a,
    groups: Vec<Vec<Item<'a, Message>>>,
) -> Element<'a, Message> {
    let trigger = Rc::new(trigger);
    let groups: Rc<[Vec<Item<'a, Message>>]> = groups.into();
    fleeting(move || {
        let (trigger, groups) = (Rc::clone(&trigger), Rc::clone(&groups));
        dropdown_menu(
            move |handle| handle.trigger(trigger(handle.is_open())),
            move |_| items(&groups),
        )
        .align(Align::Start)
        .into()
    })
    .boxed()
}

/// A context menu, which opens where it is placed and has no button. `on_close`
/// is published when it is dismissed and after an item is chosen.
pub(super) fn floating<'a, Message: Clone + 'static>(
    groups: Vec<Vec<Item<'a, Message>>>,
    on_close: Message,
) -> Element<'a, Message> {
    let on_leave = on_close.clone();
    dropdown_menu(
        |_| layout::space().width(1).height(1),
        move |_| {
            let on_leave = on_leave.clone();
            // Close the menu when the content below it scrolls, since the item
            // it is for moves away.
            listener(items(&groups), move |event, reception| {
                let is_scroll = matches!(event, Event::Mouse(mouse::Event::WheelScrolled { .. }));
                let is_scroll = is_scroll && reception == Reception::Outside;
                (is_scroll || is_focus_change(event)).then(|| on_leave.clone())
            })
            .boxed()
        },
    )
    .open(true)
    .on_open_change(move |_| on_close.clone())
    .align(Align::Start)
    .side_offset(0.0)
    .into()
}

fn items<'a, Message: Clone + 'static>(groups: &[Vec<Item<'a, Message>>]) -> Element<'a, Message> {
    let mut parts: Vec<View<'a, Message>> = Vec::new();
    for group in groups.iter().filter(|group| !group.is_empty()) {
        if !parts.is_empty() {
            parts.push(
                container(divider::card())
                    .width(Fill)
                    .padding(padding::vertical(4))
                    .into(),
            );
        }
        parts.extend(group.iter().cloned().map(Item::view));
    }
    let least = LEAST - 2.0 * INSET;
    column(parts).width(Fill.min(least)).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::button;
    use iced::keyboard::key::Named;

    fn boats<'a>() -> crate::testing::View<'a, &'static str> {
        let menu = menu(
            |is_open| button::secondary(if is_open { "Close" } else { "Boats" }),
            vec![
                vec![
                    item(icon::copy, "Rename", "rename"),
                    item(icon::eye_off, "Hide", "hide").checked(true),
                ],
                vec![item(icon::x, "Sink", "sink").danger()],
            ],
        );
        crate::testing::plain(menu, (1024.0, 768.0))
    }

    #[test]
    fn a_line_goes_all_the_way_between_two_groups() {
        const SIZE: (f32, f32) = (240.0, 120.0);
        let groups = [
            vec![item(icon::copy, "Rename", ())],
            vec![item(icon::x, "Sink", ())],
        ];
        for name in ["dark", "light"] {
            let theme = theme::scheme::find(name)
                .map(|scheme| Theme::from(&scheme))
                .unwrap();
            let menu = container(items(&groups)).width(Fill).height(Fill).into();
            let picture = crate::testing::picture(menu, SIZE, None, &theme, 1.0);
            let rows: Vec<&[u8]> = picture.pixels.chunks(picture.width as usize * 4).collect();
            let ground = &rows[rows.len() - 1][..4];
            let is_line = |row: &&&[u8]| row.chunks(4).all(|pixel| pixel != ground);
            let lines = rows.iter().filter(is_line).count();
            assert_eq!(lines, 1);
        }
    }

    #[test]
    fn a_menu_is_as_wide_as_its_words_within_limits() {
        // The width of the background of the hovered item.
        let width = |label: &'static str| {
            const SIZE: (f32, f32) = (600.0, 100.0);
            let theme = crate::testing::theme();
            let menu = || floating(vec![vec![item(icon::copy, label, ())]], ());
            let draw = |pointer| crate::testing::picture(menu(), SIZE, pointer, &theme, 1.0);
            let (lit, idle) = (draw(Some((60.0, 20.0))), draw(None));
            // A row of pixels below the rounded corners and above the text.
            let start = 12 * lit.width as usize * 4;
            let row = start..start + lit.width as usize * 4;
            let pixels = lit.pixels[row.clone()].chunks(4);
            let pixels = pixels.zip(idle.pixels[row].chunks(4));
            pixels.filter(|(lit, idle)| lit != idle).count() as f32
        };
        let least = LEAST - 2.0 * INSET;
        assert!((width("Copy") - least).abs() <= 2.0, "{}", width("Copy"));
        let fitting = width("Mark as Unresolved for Everyone");
        assert!(fitting > least + 10.0, "{fitting}");
        let most = LABEL_MOST + 40.0;
        let long = width("Remove the Reaction of Someone With a Name That Does Not End");
        // The text is cut after the last letter that fits.
        assert!(long > most - 12.0 && long <= most, "{long}");
    }

    #[test]
    fn a_press_opens_the_menu_and_a_choice_closes_it() {
        let mut ui = boats();
        assert!(ui.find("Sink").is_err());
        ui.click("Boats").unwrap();
        assert!(ui.find("Close").is_ok());
        ui.click("Hide").unwrap();
        crate::testing::settle(&mut ui);
        assert!(ui.find("Sink").is_err());
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, ["hide"]);
    }

    #[test]
    fn the_keyboard_moves_chooses_and_closes() {
        let mut ui = boats();
        crate::testing::focus_next(&mut ui);
        let _ = ui.tap_key(Named::ArrowDown);
        crate::testing::settle(&mut ui);
        let _ = ui.tap_key(Named::End);
        let _ = ui.tap_key(Named::Enter);
        crate::testing::settle(&mut ui);
        assert!(ui.find("Sink").is_err());
        let _ = ui.tap_key(Named::ArrowDown);
        crate::testing::settle(&mut ui);
        assert!(ui.find("Sink").is_ok());
        let _ = ui.tap_key(Named::Escape);
        crate::testing::settle(&mut ui);
        assert!(ui.find("Sink").is_err());
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, ["sink"]);
    }

    /// A menu near the left or the right edge of a window.
    fn harbor<'a>(is_right: bool) -> Element<'a, &'static str> {
        let berths = vec![
            vec![
                plain("Every Berth", "every").chosen(false),
                plain("Only Free Ones", "free").chosen(true),
            ],
            vec![plain("Tides", "tides").checked(true)],
        ];
        let menu = menu(
            |_| button::secondary("Harbor"),
            vec![vec![
                item(icon::copy, "Rename", "rename"),
                submenu(icon::bell, "Berths", berths).detail(Some("Only Free Ones")),
                item(icon::eye_off, "Hide", "hide"),
                item(icon::x, "Sink", "sink"),
            ]],
        );
        let menu = container(container(menu).width(100));
        let menu = menu.width(Fill).height(Fill);
        if is_right {
            menu.align_x(iced::Right).into()
        } else {
            menu.into()
        }
    }

    const WINDOW: (f32, f32) = (800.0, 500.0);

    fn opened<'a>(is_right: bool) -> crate::testing::View<'a, &'static str> {
        let mut ui = crate::testing::view(harbor(is_right), WINDOW);
        ui.click("Harbor").unwrap();
        crate::testing::settle(&mut ui);
        ui
    }

    fn middle(ui: &mut crate::testing::View<'_, &'static str>, words: &str) -> iced::Point {
        let found = ui.find(words).unwrap();
        found.visible_bounds().unwrap().center()
    }

    #[test]
    fn a_submenu_opens_under_the_pointer_and_by_a_press() {
        let mut ui = opened(false);
        assert!(ui.find("Every Berth").is_err());
        let berths = middle(&mut ui, "Berths");
        crate::testing::hover(&mut ui, berths.x, berths.y);
        crate::testing::settle(&mut ui);
        assert!(ui.find("Every Berth").is_ok());

        let mut ui = opened(false);
        ui.click("Berths").unwrap();
        crate::testing::settle(&mut ui);
        assert!(ui.find("Every Berth").is_ok(), "a press keeps it open");
        ui.click("Every Berth").unwrap();
        crate::testing::settle(&mut ui);
        assert!(ui.find("Rename").is_err(), "a choice closes all of it");
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["every"]);
    }

    #[test]
    fn a_submenu_stays_in_the_window_on_either_side() {
        for is_right in [false, true] {
            let mut ui = opened(is_right);
            ui.click("Berths").unwrap();
            crate::testing::settle(&mut ui);
            let trigger = middle(&mut ui, "Berths");
            let choice = middle(&mut ui, "Every Berth");
            assert_eq!(choice.x < trigger.x, is_right);
            assert!(choice.x > 0.0 && choice.x < WINDOW.0);
        }
    }

    #[test]
    fn a_submenu_stays_open_while_the_pointer_goes_to_it_across_other_items() {
        let mut ui = opened(false);
        let from = middle(&mut ui, "Berths");
        crate::testing::hover(&mut ui, from.x, from.y);
        crate::testing::settle(&mut ui);
        let to = middle(&mut ui, "Tides");
        assert!(to.y > middle(&mut ui, "Hide").y, "the way leads across it");
        for step in 1..=20 {
            let at = |from: f32, to: f32| from + (to - from) * step as f32 / 20.0;
            crate::testing::hover(&mut ui, at(from.x, to.x), at(from.y, to.y));
            assert!(ui.find("Tides").is_ok(), "step {step}");
        }
        ui.click("Tides").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["tides"]);
    }

    #[test]
    fn the_keyboard_opens_leaves_and_chooses_in_a_submenu() {
        let open = || {
            let mut ui = crate::testing::view(harbor(false), WINDOW);
            crate::testing::focus_next(&mut ui);
            for key in [Named::ArrowDown, Named::ArrowDown, Named::ArrowRight] {
                let _ = ui.tap_key(key);
                crate::testing::settle(&mut ui);
            }
            assert!(ui.find("Every Berth").is_ok());
            ui
        };
        let mut ui = open();
        let _ = ui.tap_key(Named::ArrowLeft);
        crate::testing::settle(&mut ui);
        assert!(ui.find("Every Berth").is_err() && ui.find("Rename").is_ok());

        let mut ui = open();
        let _ = ui.tap_key(Named::Escape);
        crate::testing::settle(&mut ui);
        assert!(ui.find("Every Berth").is_err());
        assert_eq!(ui.into_messages().count(), 0);

        let mut ui = open();
        let _ = ui.tap_key(Named::ArrowDown);
        let _ = ui.tap_key(Named::Enter);
        crate::testing::settle(&mut ui);
        assert!(ui.find("Rename").is_err());
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), ["free"]);
    }

    #[test]
    fn the_items_of_a_submenu_can_be_mapped() {
        let inner = vec![vec![plain("Low", 1), plain("High", 2)]];
        let item = submenu(icon::bell, "Tides", inner).map(|tide| tide * 10);
        let Content::Submenu { groups, .. } = item.content else {
            panic!("it is still a submenu");
        };
        let tides = groups[0].iter().map(|item| match item.content {
            Content::Action { on_select, .. } => on_select,
            _ => 0,
        });
        assert_eq!(tides.collect::<Vec<_>>(), [10, 20]);
    }

    #[test]
    fn the_menu_closes_when_the_window_loses_the_focus() {
        let mut ui = boats();
        ui.click("Boats").unwrap();
        assert!(ui.find("Sink").is_ok());
        ui.simulate([iced::Event::Window(iced::window::Event::Unfocused)]);
        assert!(ui.find("Sink").is_err());
        ui.click("Boats").unwrap();
        assert!(ui.find("Sink").is_ok());
    }

    #[test]
    fn a_press_outside_closes_the_menu() {
        let mut ui = boats();
        ui.click("Boats").unwrap();
        crate::testing::click(&mut ui, 900.0, 700.0);
        crate::testing::settle(&mut ui);
        assert!(ui.find("Sink").is_err());
        assert_eq!(ui.into_messages().count(), 0);
    }
}
