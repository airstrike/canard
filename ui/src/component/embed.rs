//! Cards in messages: the preview of a linked page, with its title,
//! description and picture, and the card of a message from an integration.

mod removable;

use std::borrow::Cow;

use icedcn::Weight;

use self::removable::{Press, removable};
use super::{Tone, View, button, column, container, glyph, text};
use crate::{Element, Fill, Widget, icon, layout, theme};

/// The maximum width of a link preview.
const WIDTH: f32 = 432.0;
/// The maximum width of a card for a whole message.
const CARD: f32 = 520.0;
/// The width of the colored bar at the left edge.
const EDGE: f32 = 4.0;
/// The width and height of the button to the right of a preview that removes
/// it.
const REMOVE: f32 = 24.0;

/// The preview of a linked page, or the card for a whole message.
pub struct Embed<'a, Message> {
    site: Option<Cow<'a, str>>,
    title: Cow<'a, str>,
    description: Option<Cow<'a, str>>,
    /// The content at the bottom: the picture of a preview, or the text of a
    /// card.
    end: Option<Element<'a, Message>>,
    on_press: Option<Message>,
    is_card: bool,
    /// The color of the bar at the left.
    edge: Option<Tone>,
}

/// The preview of a page with this title. Pressing the title opens the page.
pub fn embed<'a, Message>(title: impl Into<Cow<'a, str>>, on_press: Message) -> Embed<'a, Message> {
    Embed {
        site: None,
        title: title.into(),
        description: None,
        end: None,
        on_press: Some(on_press),
        is_card: false,
        edge: None,
    }
}

/// A card that shows a whole message. Its title is a link if `on_press` is set.
pub fn card<'a, Message>(
    title: impl Into<Cow<'a, str>>,
    on_press: Option<Message>,
) -> Embed<'a, Message> {
    Embed {
        site: None,
        title: title.into(),
        description: None,
        end: None,
        on_press,
        is_card: true,
        edge: None,
    }
}

impl<'a, Message: Clone + 'static> Embed<'a, Message> {
    /// Set the text above the title: the name of the site in a preview, or the
    /// person's name on a card.
    pub fn site(mut self, name: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.site = name.map(Into::into);
        self
    }

    /// Set the description of the page in a preview, or a line of details on a
    /// card.
    pub fn description(mut self, words: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.description = words.map(Into::into);
        self
    }

    /// Show a picture of the page below the text.
    pub fn picture(mut self, picture: Option<Element<'a, Message>>) -> Self {
        self.end = picture;
        self
    }

    /// Show the text of a card below its title.
    pub fn body(mut self, body: Option<Element<'a, Message>>) -> Self {
        self.end = body;
        self
    }

    /// Set the color of the bar at the left edge.
    pub fn edge(mut self, tone: Option<Tone>) -> Self {
        self.edge = tone;
        self
    }

    fn element(self) -> Element<'a, Message> {
        let is_card = self.is_card;
        let width = if is_card { CARD } else { WIDTH };
        let title = text::body(self.title).weight(Weight::Semibold);
        let title: View<'a, Message> = match self.on_press {
            Some(message) => button::bare(title.style(Tone::Accent))
                .on_press(message)
                .into(),
            None => title.into(),
        };
        let description = self.description.map(|words| {
            if is_card {
                return text::small(words).into();
            }
            text::role(words, theme::TEXT_BASE, Weight::Normal, Tone::Body).into()
        });
        let site = self.site.map(|name| {
            if is_card {
                return text::role(name, theme::TEXT_BASE, Weight::Semibold, Tone::Title).into();
            }
            text::caption(name).into()
        });
        let parts = site
            .into_iter()
            .chain([title])
            .chain(description)
            .chain(self.end.map(View::from));
        let words = container(column(parts).spacing(theme::MARGIN).width(Fill))
            .padding([10, 14])
            .width(Fill);
        let edge = container(layout::space())
            .width(EDGE)
            .height(Fill)
            .style(theme::container::embed_edge(self.edge));
        let card = container(words)
            .padding(crate::padding::left(EDGE))
            .width(Fill)
            .style(theme::container::embed);
        let shown = layout::stack![Element::from(card), Element::from(edge)]
            .width(Fill.max(width))
            .boxed();
        if !is_card {
            return shown;
        }
        // Leave a gap to the line with the sender, and to the next message.
        container(shown).padding([2, 0]).width(Fill).into()
    }
}

super::element!(Embed);

/// An empty element among the previews. The app wraps it in a sensor, which
/// tells when the message comes near the visible area, so that its previews can
/// be loaded.
pub fn sensor<'a, Message: 'a>() -> Element<'a, Message> {
    layout::space().boxed()
}

/// Show a button beside a preview on hover, for removing it. `on_remove` gets
/// whether the Shift key is held.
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

/// Lay out the previews of a message in a column. Pass the [`sensor`] while more
/// previews can still be loaded. On its own the sensor takes no space.
pub fn list<'a, Message: 'a>(
    previews: Vec<Element<'a, Message>>,
    sensor: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let has_some = !previews.is_empty();
    let previews = column(previews).spacing(theme::MARGIN).width(Fill);
    let previews = has_some.then(|| container(previews).padding([4, 0]).width(Fill).into());
    // The sensor is always the first child, so that the widget tree keeps its
    // state when previews are added.
    let parts = sensor.map(View::from).into_iter().chain(previews);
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
            // The pointer is outside of the preview when the Shift key changes.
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
    fn a_card_opens_its_title_if_that_is_a_link() {
        for (on_press, expected) in [(Some("open"), vec!["open"]), (None, vec![])] {
            let card = card("Tag created", on_press).site(Some("ada"));
            let card = card
                .edge(Some(Tone::Success))
                .body(Some(text::body("v1").into()));
            let mut ui = testing::view(Element::from(card), (700.0, 200.0));
            assert!(ui.find("ada").is_ok() && ui.find("v1").is_ok());
            ui.click("Tag created").unwrap();
            assert_eq!(ui.into_messages().collect::<Vec<_>>(), expected);
        }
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
