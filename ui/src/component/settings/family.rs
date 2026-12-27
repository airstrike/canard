//! A searchable font family picker for either of the typography settings.

use iced::Length;
use iced::widget::combo_box;

use crate::component::tooltip::{Side, tooltip};
use crate::component::{Tone, button, glyph, row};
use crate::{Center, Element, Fill, Widget, font, icon, layout, theme};

const FIELD: f32 = 236.0;
const RESET: f32 = 28.0;

/// Choose an installed or Google family, or restore this setting's default.
pub fn family<'a, Message: Clone + 'static>(
    catalog: &'a font::Catalog,
    default: &'static str,
    chosen: Option<&str>,
    on_pick: impl Fn(Option<String>) -> Message + 'a,
    on_close: Message,
) -> Element<'a, Message> {
    let current = chosen.unwrap_or(default);
    let selected = font::Item::Selected(current.into());
    // Keep the fields aligned without an invisible click or focus target.
    let restore = if current == default {
        layout::space().width(RESET).height(RESET).boxed()
    } else {
        let cross = glyph(icon::x()).size(15.0).tone(Tone::Muted);
        let reset = button::square(cross, RESET).on_press(on_pick(None));
        tooltip(reset, Side::Left, "Restore default")
    };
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
    row![restore, field]
        .spacing(theme::MARGIN)
        .align_y(Center)
        .width(Length::FillPortion(3).max(RESET + theme::MARGIN + FIELD))
        .into()
}

#[cfg(test)]
mod tests {
    use iced::keyboard::key::Named;

    use super::*;
    use crate::testing;

    fn picker<'a>(
        catalog: &'a font::Catalog,
        default: &'static str,
        chosen: Option<&str>,
    ) -> Element<'a, Option<String>> {
        family(
            catalog,
            default,
            chosen,
            |value| value,
            Some("closed".to_owned()),
        )
    }

    #[tokio::test]
    async fn keyboard_search_only_offers_fonts_and_recognizes_the_default_family() {
        let catalog = testing::first(font::catalog()).await.unwrap();
        let choose = |chosen, query: &str| {
            let field = picker(&catalog, font::UI_FAMILY, chosen);
            let mut ui = testing::view(field, (400.0, 500.0));
            testing::click(&mut ui, 60.0, 16.0);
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
    async fn the_default_has_no_reset_control() {
        let catalog = testing::first(font::catalog()).await.unwrap();
        for chosen in [None, Some(font::UI_FAMILY)] {
            let field = picker(&catalog, font::UI_FAMILY, chosen);
            let mut ui = testing::view(field, (400.0, 200.0));
            assert!(ui.find(testing::symbol("x")).is_err());
            testing::click(&mut ui, RESET / 2.0, 16.0);
            testing::wait(&mut ui);
            assert!(ui.find("Restore default").is_err());
            assert_eq!(ui.into_messages().count(), 0);
        }
    }

    #[tokio::test]
    async fn the_cross_shows_its_tooltip_after_a_pause_and_restores_the_default() {
        let catalog = testing::first(font::catalog()).await.unwrap();
        let field = picker(&catalog, font::UI_FAMILY, Some(font::MONO_FAMILY));
        let mut ui = testing::view(field, (400.0, 200.0));
        let cross = testing::symbol("x");
        let center = ui.find(cross).unwrap().bounds().center();
        testing::hover(&mut ui, center.x, center.y);
        assert!(ui.find("Restore default").is_err());
        testing::rest(&mut ui, center.x, center.y);
        ui.find("Restore default").unwrap();
        ui.click(cross).unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [None]);
    }

    #[tokio::test]
    async fn only_hovering_the_cross_fills_the_button() {
        let catalog = testing::first(font::catalog()).await.unwrap();
        let theme = testing::theme();
        let draw = |pointer| {
            let field = picker(&catalog, font::UI_FAMILY, Some(font::MONO_FAMILY));
            testing::picture(field, (300.0, 64.0), pointer, &theme, 1.0).pixels
        };
        let idle = draw(None);
        let hovered = draw(Some((RESET / 2.0, 16.0)));
        // Sample inside the button but clear of the glyph, then in the gap.
        let pixel = |x: usize| (300 * 16 + x) * 4..(300 * 16 + x + 1) * 4;
        assert_eq!(idle[pixel(4)], idle[pixel(32)]);
        assert_ne!(hovered[pixel(4)], idle[pixel(4)]);
        assert_eq!(hovered[pixel(32)], idle[pixel(32)]);
    }

    #[tokio::test]
    async fn the_field_stays_to_the_right_of_the_cross_even_in_a_narrow_row() {
        use crate::component::settings;

        let catalog = testing::first(font::catalog()).await.unwrap();
        for width in [340.0, 480.0, 592.0] {
            let field = picker(&catalog, font::MONO_FAMILY, Some("Avenir Next"));
            let row = settings::setting("Code Font").control(field);
            let mut ui = testing::view(row.into(), (width, 240.0));
            let label = ui.find("Code Font").unwrap().bounds();
            let reset = ui.find(testing::symbol("x")).unwrap().bounds();
            assert!(reset.x > label.x + label.width);
            if width >= 480.0 {
                let expected = width - FIELD - theme::MARGIN - RESET / 2.0;
                assert!(
                    (reset.center_x() - expected).abs() < 1.0,
                    "{width} {reset:?}"
                );
            }
            testing::click(&mut ui, reset.center_x() + 40.0, reset.center_y());
            ui.typewrite("Hanken Grotesk");
            ui.tap_key(Named::Enter);
            assert_eq!(
                ui.into_messages().collect::<Vec<_>>(),
                [Some(font::UI_FAMILY.to_owned())]
            );
        }
    }

    #[tokio::test]
    async fn the_list_opens_above_a_low_field_and_accepts_a_click() {
        let catalog = testing::first(font::catalog()).await.unwrap();
        let field = picker(&catalog, font::MONO_FAMILY, None);
        let element = crate::component::container(field).padding(crate::padding::top(120));
        let mut ui = testing::view(element.into(), (300.0, 170.0));
        testing::click(&mut ui, 60.0, 136.0);
        ui.typewrite("Hanken Grotesk");
        testing::click(&mut ui, 60.0, 105.0);
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            [Some(font::UI_FAMILY.to_owned())]
        );
    }
}
