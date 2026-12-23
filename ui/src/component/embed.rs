//! What a link in a message leads to: the title of the page, what it says of
//! itself and a picture.

mod removable;

use std::borrow::Cow;

use icedcn::Weight;

use self::removable::{Press, removable};
use super::{Tone, View, button, column, container, glyph, text};
use crate::{Element, Fill, Widget, icon, layout, theme};

/// The widest that a preview gets.
const WIDTH: f32 = 432.0;
/// The bar at the left edge.
const EDGE: f32 = 4.0;
/// The button that removes a preview, at the right of it.
const REMOVE: f32 = 24.0;

/// A page that a message links to.
pub struct Embed<'a, Message> {
    site: Option<Cow<'a, str>>,
    title: Cow<'a, str>,
    description: Option<Cow<'a, str>>,
    picture: Option<Element<'a, Message>>,
    on_press: Message,
}

/// The page with this title, which a press opens.
pub fn embed<'a, Message>(title: impl Into<Cow<'a, str>>, on_press: Message) -> Embed<'a, Message> {
    Embed {
        site: None,
        title: title.into(),
        description: None,
        picture: None,
        on_press,
    }
}

impl<'a, Message: Clone + 'static> Embed<'a, Message> {
    /// Say which site the page is on.
    pub fn site(mut self, name: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.site = name.map(Into::into);
        self
    }

    /// Say what the page says of itself.
    pub fn description(mut self, words: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.description = words.map(Into::into);
        self
    }

    /// Show a picture of the page below its words.
    pub fn picture(mut self, picture: Option<Element<'a, Message>>) -> Self {
        self.picture = picture;
        self
    }

    fn element(self) -> Element<'a, Message> {
        let title = text::body(self.title)
            .weight(Weight::Semibold)
            .style(Tone::Accent);
        let title = button::bare(title).on_press(self.on_press);
        let description = self
            .description
            .map(|words| text::role(words, theme::TEXT_BASE, Weight::Normal, Tone::Body).into());
        let site = self.site.map(|name| text::caption(name).into());
        let parts = site
            .into_iter()
            .chain([View::from(title)])
            .chain(description)
            .chain(self.picture.map(View::from));
        let words = container(column(parts).spacing(theme::MARGIN).width(Fill))
            .padding([10, 14])
            .width(Fill);
        let edge = container(layout::space())
            .width(EDGE)
            .height(Fill)
            .style(theme::container::embed_edge);
        let card = container(words)
            .padding(crate::padding::left(EDGE))
            .width(Fill)
            .style(theme::container::embed);
        layout::stack![Element::from(card), Element::from(edge)]
            .width(Fill.max(WIDTH))
            .boxed()
    }
}

super::element!(Embed);

/// Something without a size among the previews, which only notices that they
/// come near.
pub fn scout<'a, Message: 'a>() -> Element<'a, Message> {
    layout::space().boxed()
}

/// Put a button beside a preview that removes it, for while the pointer is
/// there. `on_remove` gets whether the Shift key is held.
pub fn with_remove<'a, Message: Clone + 'static>(
    preview: Element<'a, Message>,
    on_remove: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    let remove = glyph(icon::x()).size(18.0).tone(Tone::Muted);
    let remove = button::square(remove, REMOVE).on_press(Press::Remove);
    let preview = container(preview.map(Press::Other).boxed())
        .padding(crate::padding::right(REMOVE + EDGE))
        .width(Fill);
    let shown = layout::hover(Element::from(preview), Element::from(layout::right(remove)));
    let shown = container(shown.boxed()).width(Fill.max(WIDTH + EDGE + REMOVE));
    removable(shown.into(), on_remove).boxed()
}

/// Lay out the previews of a message below each other, with the [`scout`] of
/// those that are still to come. Without previews that takes no room.
pub fn list<'a, Message: 'a>(
    previews: Vec<Element<'a, Message>>,
    scout: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let has_some = !previews.is_empty();
    let previews = column(previews).spacing(theme::MARGIN).width(Fill);
    let previews = has_some.then(|| container(previews).padding([4, 0]).width(Fill).into());
    // The scout stays the first, so that it is not taken for a new one.
    let parts = scout.map(View::from).into_iter().chain(previews);
    column(parts).width(Fill).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    #[test]
    fn a_preview_opens_its_page_by_the_title() {
        let preview = embed("Tide tables", "open").description(Some("A century of them."));
        let mut ui = testing::view(Element::from(preview), (600.0, 200.0));
        assert!(ui.find("A century of them.").is_ok());
        ui.click("Tide tables").unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, ["open"]);
    }

    #[test]
    fn a_preview_is_removed_at_once_with_shift() {
        use iced::Event;
        use iced::keyboard::{Event::ModifiersChanged, Modifiers};

        let preview = || {
            let preview = embed("Tide tables", "open").site(Some("Almanac"));
            let preview = with_remove(preview.into(), |is_sure| match is_sure {
                true => "remove",
                false => "ask",
            });
            list(vec![preview], None)
        };
        let beside = WIDTH + EDGE + REMOVE / 2.0;
        let mut ui = testing::view(preview(), (600.0, 200.0));
        assert!(ui.find("Almanac").is_ok());
        testing::hover(&mut ui, beside, 10.0);
        testing::redraw(&mut ui);
        testing::click(&mut ui, beside, 10.0);
        let mut held = |modifiers| {
            // Some other place has the pointer meanwhile.
            testing::hover(&mut ui, 590.0, 190.0);
            ui.simulate([Event::Keyboard(ModifiersChanged(modifiers))]);
            testing::click(&mut ui, beside, 10.0);
        };
        held(Modifiers::SHIFT);
        held(Modifiers::empty());
        ui.click("Tide tables").unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert_eq!(messages, ["ask", "remove", "ask", "open"]);
    }

    #[test]
    fn a_long_preview_stays_in_a_narrow_conversation() {
        let preview = || {
            let title = "One page with a rather long title that goes on ".repeat(3);
            Element::from(embed(title, ()).description(Some("words ".repeat(60))))
        };
        for width in [200.0, 900.0] {
            let mut ui = testing::view(list(vec![preview()], None), (width, 900.0));
            let words = ui.find("words ".repeat(60).as_str()).unwrap();
            let bounds = iced_test::selector::Bounded::bounds(&words);
            assert!(bounds.x + bounds.width <= width.min(WIDTH), "{bounds:?}");
        }
    }
}
