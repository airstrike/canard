//! A searchable font family picker for either of the typography settings.

use iced::Length;
use iced::widget::combo_box;

use crate::{Element, Widget, font, theme};

/// Choose an installed or Google family. The first entry restores the default
/// independently of the other font setting.
pub fn family<'a, Message: Clone + 'static>(
    catalog: &'a font::Catalog,
    default: &'static str,
    chosen: Option<&str>,
    on_pick: impl Fn(Option<String>) -> Message + 'a,
    on_close: Message,
) -> Element<'a, Message> {
    let selected = font::Item::Selected(chosen.unwrap_or(default).into());
    // Both pickers share the catalog's entries. The menu only lays out the
    // visible rows and opens above the field if there is more room there.
    combo_box::ComboBox::new(
        &catalog.choices,
        "Search fonts",
        Some(&selected),
        move |item| {
            let name = match item {
                font::Item::Reset => None,
                font::Item::Local(name) | font::Item::Google(name) | font::Item::Selected(name) => {
                    (name.as_ref() != default).then(|| name.to_string())
                }
            };
            on_pick(name)
        },
    )
    .on_close(on_close)
    .width(236)
    .menu_height(Length::Fit.max(288))
    .padding([7, 10])
    .size(theme::TEXT_BASE)
    .boxed()
}

#[cfg(test)]
mod tests {
    use iced::keyboard::key::Named;

    use super::*;
    use crate::testing;

    #[tokio::test]
    async fn search_selects_a_family_and_the_first_entry_resets_it() {
        let catalog = testing::first(font::catalog()).await.unwrap();
        let choose = |chosen, query: &str| {
            let field = family(
                &catalog,
                font::UI_FAMILY,
                chosen,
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
        assert_eq!(choose(Some(font::MONO_FAMILY), ""), [None]);
        assert_eq!(choose(None, "abeezee"), [Some("ABeeZee".to_owned())]);
    }

    #[tokio::test]
    async fn the_list_opens_above_a_low_field_and_accepts_a_click() {
        let catalog = testing::first(font::catalog()).await.unwrap();
        let field = family(
            &catalog,
            font::MONO_FAMILY,
            None,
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
