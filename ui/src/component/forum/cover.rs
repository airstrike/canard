//! A post in the gallery layout: its author and title, its pictures, and its
//! replies and reactions.

use std::borrow::Cow;

use iced::border::Radius;
use icedcn::widget::text::Wrapping;
use icedcn::widget::{aspect_ratio, skeleton};
use icedcn::{Top, Weight};

use super::{Tone, View, answers, title};
use crate::component::{button, column, container, glyph, row, text};
use crate::{Center, Element, Fill, icon, layout, padding, theme};

/// The maximum width of a post. The gallery adds columns, up to three, so that
/// posts don't get wider.
pub(super) const WIDTH: f32 = 480.0;

/// The width of the picture area divided by its height.
const RATIO: f32 = 1.5;
/// The gap between two pictures.
const GAP: f32 = 2.0;
/// The maximum number of pictures that are shown.
pub const MAX: usize = 4;

/// What shows below the title.
enum Face<'a, Message> {
    Loading,
    Pictures(Vec<Element<'a, Message>>),
    Words(Cow<'a, str>),
}

/// A post in the gallery.
pub struct Cover<'a, Message> {
    title: Cow<'a, str>,
    author: Option<(Cow<'a, str>, Tone)>,
    ago: Option<String>,
    face: Face<'a, Message>,
    more: usize,
    has_gif: bool,
    has_video: bool,
    answers: Option<String>,
    reaction: Option<Element<'a, Message>>,
    is_open: bool,
    is_unread: bool,
    mentions: usize,
    on_press: Message,
}

/// The post with this title. It shows placeholders for the content, which is
/// still loading.
pub fn cover<'a, Message>(title: impl Into<Cow<'a, str>>, on_press: Message) -> Cover<'a, Message> {
    Cover {
        title: title.into(),
        author: None,
        ago: None,
        face: Face::Loading,
        more: 0,
        has_gif: false,
        has_video: false,
        answers: None,
        reaction: None,
        is_open: false,
        is_unread: false,
        mentions: 0,
        on_press,
    }
}

impl<'a, Message> Cover<'a, Message> {
    /// Set who wrote the post, the `tone` of their name, and how long ago.
    pub fn author(mut self, name: impl Into<Cow<'a, str>>, tone: Tone, ago: String) -> Self {
        self.author = Some((name.into(), tone));
        self.ago = Some(ago);
        self
    }

    /// Show up to [`MAX`] pictures. Create each with the right [`corners`].
    /// `more` is how many pictures are left out.
    pub fn pictures(mut self, pictures: Vec<Element<'a, Message>>, more: usize) -> Self {
        self.face = Face::Pictures(pictures);
        self.more = more;
        self
    }

    /// Show the start of the text, for a post without pictures.
    pub fn words(mut self, words: impl Into<Cow<'a, str>>) -> Self {
        self.face = Face::Words(words.into());
        self
    }

    /// Show badges for a GIF or a video in the post.
    pub fn moving(mut self, has_gif: bool, has_video: bool) -> Self {
        self.has_gif = has_gif;
        self.has_video = has_video;
        self
    }

    /// Show the number of replies.
    pub fn answers(mut self, count: Option<String>) -> Self {
        self.answers = count;
        self
    }

    /// Show a reaction to the post.
    pub fn reaction(mut self, reaction: Option<Element<'a, Message>>) -> Self {
        self.reaction = reaction;
        self
    }

    /// Whether the post has unread messages, which makes its title stand out.
    pub fn unread(mut self, is_unread: bool) -> Self {
        self.is_unread = is_unread;
        self
    }

    /// Set how many unread messages mention the signed-in user.
    pub fn mentions(mut self, count: usize) -> Self {
        self.mentions = count;
        self
    }

    /// Whether this post is open, which highlights its cover.
    pub fn open(mut self, is_open: bool) -> Self {
        self.is_open = is_open;
        self
    }
}

impl<'a, Message: Clone + 'static> Cover<'a, Message> {
    fn element(self) -> Element<'a, Message> {
        const LINE: f32 = 20.0;
        const FOOT: f32 = 28.0;

        let heading: View<'a, Message> = match self.author {
            Some((name, tone)) => {
                let name = text::role(name, theme::TEXT_BASE, Weight::Semibold, tone);
                let ago = self
                    .ago
                    .map(|ago| View::from(text::caption(ago).wrapping(Wrapping::None)));
                row([text::snug(name).into()].into_iter().chain(ago))
                    .spacing(theme::MARGIN)
                    .align_y(Center)
                    .height(LINE)
                    .width(Fill)
                    .into()
            }
            None => container(super::bar(96.0))
                .center_y(LINE)
                .width(Fill)
                .into(),
        };
        let title = title(self.title, theme::TEXT_LARGE, self.is_unread, self.mentions);

        let round = theme::RADIUS;
        let face: View<'a, Message> = match self.face {
            Face::Loading => skeleton()
                .width(Fill)
                .height(Fill)
                .radius(theme::RADIUS)
                .into(),
            Face::Pictures(pictures) => mosaic(pictures),
            Face::Words(words) => container(text::body(words).style(Tone::Muted).width(Fill))
                .padding(padding::all(round * 1.5).bottom(0))
                .align_y(Top)
                .width(Fill)
                .height(Fill)
                .clip(true)
                .style(theme::container::excerpt)
                .into(),
        };
        let mut marks: Vec<View<'a, Message>> = Vec::new();
        if self.has_gif {
            let word = text::role("GIF", theme::TEXT_SMALL, Weight::Bold, Tone::Inherit);
            marks.push(badge(word.into()));
        }
        if self.has_video {
            marks.push(badge(
                glyph(icon::play()).size(12.0).tone(Tone::Inherit).into(),
            ));
        }
        let marks = container(row(marks).spacing(4)).padding(6);
        let more = (self.more > 0).then(|| {
            let count = format!("+{}", self.more);
            let count = text::role(count, theme::TEXT_SMALL, Weight::Semibold, Tone::Inherit);
            let count = row![glyph(icon::image()).size(12.0).tone(Tone::Inherit), count]
                .spacing(4)
                .align_y(Center);
            container(badge(count.into()))
                .padding(6)
                .width(Fill)
                .height(Fill)
                .align_x(icedcn::Right)
                .align_y(icedcn::Bottom)
        });
        let face = layout::stack([
            View::from(container(face).width(Fill).height(Fill)),
            marks.into(),
        ])
        .extend(more.map(View::from))
        .width(Fill)
        .height(Fill);
        let face = aspect_ratio(face, RATIO).width(Fill);

        let count = self.answers.map(answers);
        let foot = row(count
            .into_iter()
            .chain([layout::space().width(Fill).into()])
            .chain(self.reaction.map(View::from)))
        .align_y(Center)
        .height(FOOT)
        .width(Fill);
        let content = column![
            column![heading, title].spacing(2).width(Fill),
            Element::from(face),
            foot
        ]
        .spacing(theme::MARGIN)
        .width(Fill);
        button::block(
            container(content).padding(padding::vertical(10)),
            crate::Shrink,
        )
        .style(theme::button::post(self.is_open))
        .on_press(self.on_press)
        .into()
    }
}

crate::component::element!(Cover);

/// A badge on top of a picture, readable on any picture.
fn badge<'a, Message: 'a>(content: View<'a, Message>) -> View<'a, Message> {
    container(content)
        .padding(padding::horizontal(6))
        .center_y(22)
        .style(theme::container::badge)
        .into()
}

/// Lay out up to four pictures. Two are side by side. Of three, the last two
/// are stacked beside the first. Four are in two rows.
fn mosaic<'a, Message: 'a>(pictures: Vec<Element<'a, Message>>) -> View<'a, Message> {
    let line = |pictures: Vec<Element<'a, Message>>| {
        View::from(row(pictures).spacing(GAP).width(Fill).height(Fill))
    };
    let stack = |pictures: Vec<Element<'a, Message>>| {
        View::from(column(pictures).spacing(GAP).width(Fill).height(Fill))
    };
    let mut pictures = pictures.into_iter();
    match pictures.len() {
        0..=2 => line(pictures.collect()),
        3 => {
            let first = pictures.by_ref().take(1).map(View::from);
            row(first.collect::<Vec<_>>())
                .push(stack(pictures.collect()))
                .spacing(GAP)
                .width(Fill)
                .height(Fill)
                .into()
        }
        _ => {
            let top = pictures.by_ref().take(2).collect();
            let bottom = pictures.take(2).collect();
            column![line(top), line(bottom)]
                .spacing(GAP)
                .width(Fill)
                .height(Fill)
                .into()
        }
    }
}

/// Which corners of a picture are rounded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corners(pub(in crate::component) Radius);

/// The rounded corners of the picture at `index` out of `count` on a cover.
pub fn corners(index: usize, count: usize) -> Corners {
    let round = |is_outer: bool| {
        if is_outer { theme::RADIUS } else { 0.0 }
    };
    let (top_left, top_right, bottom_right, bottom_left) = match (count, index) {
        (0 | 1, _) => (true, true, true, true),
        (2 | 3, 0) => (true, false, false, true),
        (2, _) => (false, true, true, false),
        (3, 1) => (false, true, false, false),
        (3, _) => (false, false, true, false),
        (_, index) => (index == 0, index == 1, index == 3, index == 2),
    };
    Corners(Radius {
        top_left: round(top_left),
        top_right: round(top_right),
        bottom_right: round(bottom_right),
        bottom_left: round(bottom_left),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::component::thumbnail;
    use crate::testing;
    use iced::widget::image::Handle;

    #[test]
    fn a_cover_opens_in_every_state() {
        let picture = |count| {
            let one = |index| thumbnail::tile(None, corners(index, count));
            (0..count).map(one).collect()
        };
        for cover in [
            cover("Rust on the hull", ()),
            cover("Rust on the hull", ()).words("It is back."),
            cover("Rust on the hull", ()).pictures(picture(1), 0),
            cover("Rust on the hull", ()).pictures(picture(3), 0),
            cover("Rust on the hull", ()).pictures(picture(4), 2),
        ] {
            let mut ui = testing::view(Element::from(cover), (400.0, 500.0));
            ui.click("Rust on the hull").unwrap();
            assert_eq!(ui.into_messages().count(), 1);
        }
    }

    #[test]
    fn pictures_and_words_fill_their_place() {
        use crate::theme::scheme::DEFAULTS;

        let red = Handle::from_rgba(2, 2, [255, 0, 0, 255].repeat(4));
        let theme = Theme::from(&DEFAULTS[0]);
        let size = (400.0, 600.0);
        let (width, height) = (376.0, 376.0 / RATIO);
        for scale in [1.0, 2.0] {
            for count in 1..=MAX {
                let tiles =
                    (0..count).map(|index| thumbnail::tile(Some(&red), corners(index, count)));
                let cover = cover("Rust", ()).pictures(tiles.collect(), 0);
                let picture = testing::picture(cover.into(), size, None, &theme, scale);
                let pixels = picture.pixels.as_chunks::<4>().0;
                let area = width * height * scale * scale;
                let solid = pixels.iter().filter(|it| it[0] > 250 && it[1] < 5).count();
                let share = solid as f32 / area;
                // The four-tile case has two seams. Vello antialiases
                // their edges, leaving 97.93% pure red at 1x.
                let minimum = if picture.software && scale == 1.0 && count == 4 {
                    0.979
                } else {
                    0.98
                };
                assert!(share > minimum, "{count} tiles at {scale}x fill {share}");
            }
        }
    }

    #[test]
    fn a_long_name_is_cut_before_the_age() {
        let height = |name: &'static str| {
            let cover = cover("Rust", ()).author(name, Tone::Body, "12 days ago".into());
            let mut ui = testing::view(Element::from(cover), (260.0, 400.0));
            let age = ui.find("12 days ago").unwrap();
            iced_test::selector::Bounded::bounds(&age).height
        };
        assert_eq!(height("Ada"), height("Kasimir Oyelaran-Featherstonehaugh"));
    }

    #[test]
    fn a_press_on_a_picture_opens_the_post_too() {
        let picture = vec![thumbnail::tile(None, corners(0, 1))];
        let cover = cover("Rust", ()).pictures(picture, 0);
        let pointer = testing::interaction(cover.into(), (400.0, 400.0), (200.0, 200.0));
        assert_eq!(pointer, iced::mouse::Interaction::Pointer);
    }

    #[test]
    fn the_pictures_of_a_cover_share_its_round_corners() {
        for count in 1..=MAX {
            let all = (0..count).map(|index| corners(index, count).0);
            let mut sums = [0.0; 4];
            for radius in all {
                let each = [
                    radius.top_left,
                    radius.top_right,
                    radius.bottom_right,
                    radius.bottom_left,
                ];
                for (sum, one) in sums.iter_mut().zip(each) {
                    *sum += one;
                }
            }
            assert_eq!(sums, [theme::RADIUS; 4], "{count}");
        }
    }
}
