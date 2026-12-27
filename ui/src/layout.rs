//! Containers that arrange other widgets. Only components use these.

pub(crate) use icedcn::widget::{center, hover, stack};
use icedcn::{Bottom, Right, widget};

pub(crate) use iced::widget::space;

use crate::component::{Container, View};
use crate::{Fill, font};

/// Responsive views are built during layout, after the original view's
/// typography scope has ended.
pub(crate) fn responsive<'a, W>(
    build: impl Fn(iced::Size) -> W + 'a,
) -> iced::widget::Responsive<'a, W> {
    let typography = font::typography::current();
    iced::widget::responsive(move |size| typography.with(|| build(size)))
}

/// Dialogs, menus and popovers defer both their triggers and their panels.
/// Each nested builder captures the typography of the view that created it.
fn deferred<H, T>(build: impl Fn(&H) -> T) -> impl Fn(&H) -> T {
    let typography = font::typography::current();
    move |handle| typography.with(|| build(handle))
}

pub(crate) fn dialog<
    'a,
    Message,
    T: Into<View<'a, Message>> + 'a,
    C: Into<View<'a, Message>> + 'a,
>(
    trigger: impl Fn(&widget::dialog::Handle) -> T + 'a,
    content: impl Fn(&widget::dialog::Handle) -> C + 'a,
) -> widget::Dialog<'a, Message> {
    widget::dialog(deferred(trigger), deferred(content))
}

pub(crate) fn popover<
    'a,
    Message,
    T: Into<View<'a, Message>> + 'a,
    C: Into<View<'a, Message>> + 'a,
>(
    trigger: impl Fn(&widget::popover::Handle) -> T + 'a,
    content: impl Fn(&widget::popover::Handle) -> C + 'a,
) -> widget::Popover<'a, Message> {
    widget::popover(deferred(trigger), deferred(content))
}

pub(crate) fn dropdown_menu<
    'a,
    Message,
    T: Into<View<'a, Message>> + 'a,
    C: Into<View<'a, Message>> + 'a,
>(
    trigger: impl Fn(&widget::dropdown_menu::Handle) -> T + 'a,
    content: impl Fn(&widget::dropdown_menu::Handle) -> C + 'a,
) -> widget::DropdownMenu<'a, Message> {
    widget::dropdown_menu(deferred(trigger), deferred(content))
}

/// Center `content` horizontally.
pub(crate) fn center_x<W>(content: W) -> Container<W> {
    Container::new(content).center_x(Fill)
}

/// Center `content` vertically.
pub(crate) fn center_y<W>(content: W) -> Container<W> {
    Container::new(content).center_y(Fill)
}

/// Align `content` to the right.
pub(crate) fn right<W>(content: W) -> Container<W> {
    Container::new(content).width(Fill).align_x(Right)
}

/// Align `content` to the bottom.
pub(crate) fn bottom<W>(content: W) -> Container<W> {
    Container::new(content).height(Fill).align_y(Bottom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::{modal, text};
    use crate::font::typography::{self, Field, Settings};
    use crate::{Element, Widget, testing, theme};

    #[test]
    fn typography_reaches_dialog_rows_built_later_during_layout() {
        let mut large = Settings::default();
        large.set(Field::InterfaceSize, 18.0);
        let dialog = large.with(|| {
            modal::floating(modal::Size::Small, true, (), move || {
                assert_eq!(typography::current(), large);
                responsive(move |_| -> Element<'static, ()> {
                    assert_eq!(typography::current(), large);
                    text::body("Delayed").into()
                })
                .boxed()
            })
        });

        let mut ui = testing::view(dialog, (720.0, 480.0));
        let words = ui.find("Delayed").unwrap().bounds();
        assert!((words.height - large.interface(theme::LINE)).abs() < 1.0);
        assert_eq!(typography::current(), Settings::default());
    }

    #[test]
    fn typography_can_change_between_views_with_no_change_to_the_window() {
        let mut frames = testing::Frames::new((500.0, 150.0));
        let mut show = |size| {
            let mut typography = Settings::default();
            typography.set(Field::InterfaceSize, size);
            let ui = typography.with(|| {
                responsive(|_| -> Element<'static, ()> { text::name("A name").into() }).boxed()
            });
            frames.find(ui, "A name").unwrap()
        };
        let before = show(14.0);
        let large = show(18.0);
        assert!(large.width > before.width && large.height > before.height);
        assert_eq!(show(14.0), before);
    }
}
