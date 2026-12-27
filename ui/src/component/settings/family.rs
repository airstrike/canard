//! A searchable font family picker for either of the typography settings.

use iced::Length;
use iced::widget::combo_box;

use crate::component::{Tone, button, row, text};
use crate::{Center, Element, Fill, Widget, font, theme};

/// Choose an installed or Google family, or restore this setting's default.
/// Restoring can also dismiss a failed change or cancel a pending one.
pub fn family<'a, Message: Clone + 'static>(
    catalog: &'a font::Catalog,
    default: &'static str,
    chosen: Option<&str>,
    failed: bool,
    on_pick: impl Fn(Option<String>) -> Message + 'a,
    on_close: Message,
) -> Element<'a, Message> {
    let current = chosen.unwrap_or(default);
    let selected = font::Item::Selected(current.into());
    let restore = button::chip(text::label("Restore default").style(Tone::Inherit))
        .height(34)
        .style(theme::button::secondary)
        .on_press(on_pick(None))
        .disabled(current == default && !failed);
    // Both pickers share the catalog's entries. The menu only lays out the
    // visible rows and opens above the field if there is more room there.
    let field = combo_box::ComboBox::new(
        &catalog.choices,
        "Search fonts",
        Some(&selected),
        move |item| {
            let name = match item {
                font::Item::Local(name) | font::Item::Google(name) | font::Item::Selected(name) => {
                    name
                }
            };
            on_pick((name.as_ref() != default).then(|| name.to_string()))
        },
    )
    .on_close(on_close)
    .width(Fill)
    .menu_height(Length::Fit.max(288))
    .padding([7, 10])
    .size(theme::TEXT_BASE)
    .boxed();
    row![field, restore]
        .spacing(theme::MARGIN)
        .align_y(Center)
        .width(Length::FillPortion(3).max(348))
        .into()
}

#[cfg(test)]
mod tests {
    use iced::keyboard::key::Named;

    use super::*;
    use crate::testing;

    #[tokio::test]
    async fn keyboard_search_only_offers_fonts_and_recognizes_the_default_family() {
        let catalog = testing::first(font::catalog()).await.unwrap();
        let choose = |chosen, query: &str| {
            let field = family(
                &catalog,
                font::UI_FAMILY,
                chosen,
                false,
                |value| value,
                Some("closed".to_owned()),
            );
            let mut ui = testing::view(field, (400.0, 500.0));
            testing::click(&mut ui, 20.0, 16.0);
            ui.typewrite(query);
            ui.tap_key(Named::Enter);
            ui.into_messages().collect::<Vec<_>>()
        };
        assert_eq!(
            choose(None, "plex mono"),
            [Some(font::MONO_FAMILY.to_owned())]
        );
        assert_eq!(choose(Some(font::MONO_FAMILY), "hanken grotesk"), [None]);
        assert!(choose(Some(font::MONO_FAMILY), "restore default").is_empty());
        assert_eq!(choose(None, "abeezee"), [Some("ABeeZee".to_owned())]);
    }

    #[tokio::test]
    async fn restore_is_disabled_at_the_default_unless_a_change_failed() {
        let catalog = testing::first(font::catalog()).await.unwrap();
        let restore = |chosen, failed| {
            let field = family(
                &catalog,
                font::UI_FAMILY,
                chosen,
                failed,
                |value| value,
                Some("closed".to_owned()),
            );
            let mut ui = testing::view(field, (400.0, 200.0));
            ui.click("Restore default").unwrap();
            ui.into_messages().collect::<Vec<_>>()
        };
        assert!(restore(None, false).is_empty());
        assert!(restore(Some(font::UI_FAMILY), false).is_empty());
        assert_eq!(restore(None, true), [None]);
        assert_eq!(restore(Some(font::MONO_FAMILY), false), [None]);
    }

    #[tokio::test]
    async fn both_controls_stay_usable_in_a_narrow_row() {
        use crate::component::settings;

        let catalog = testing::first(font::catalog()).await.unwrap();
        for width in [340.0, 480.0, 592.0] {
            let field = family(
                &catalog,
                font::MONO_FAMILY,
                Some("Avenir Next"),
                false,
                |value| value,
                Some("closed".to_owned()),
            );
            let row = settings::setting("Code Font").control(field);
            let mut ui = testing::view(row.into(), (width, 240.0));
            let label = ui.find("Code Font").unwrap().bounds();
            let reset = ui.find("Restore default").unwrap().bounds();
            assert!(reset.x + reset.width <= width, "{width} {reset:?}");
            let x = reset.x - 40.0;
            assert!(x > label.x + label.width);
            testing::click(&mut ui, x, reset.center_y());
            ui.typewrite("Hanken Grotesk");
            ui.tap_key(Named::Enter);
            assert_eq!(
                ui.drain().collect::<Vec<_>>(),
                [Some(font::UI_FAMILY.to_owned())]
            );
            ui.click("Restore default").unwrap();
            assert_eq!(ui.into_messages().collect::<Vec<_>>(), [None]);
        }
    }

    #[tokio::test]
    async fn the_list_opens_above_a_low_field_and_accepts_a_click() {
        let catalog = testing::first(font::catalog()).await.unwrap();
        let field = family(
            &catalog,
            font::MONO_FAMILY,
            None,
            false,
            |value| value,
            Some("closed".to_owned()),
        );
        let element = crate::component::container(field).padding(crate::padding::top(120));
        let mut ui = testing::view(element.into(), (300.0, 170.0));
        testing::click(&mut ui, 20.0, 136.0);
        ui.typewrite("Hanken Grotesk");
        testing::click(&mut ui, 20.0, 105.0);
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            [Some(font::UI_FAMILY.to_owned())]
        );
    }
}
