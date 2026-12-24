//! An SVG drawn in a single color.

use iced::advanced::svg::{Handle, Renderer as _, Svg};
use iced::advanced::widget::{Meta, Tree};
use iced::advanced::{Layout, Widget, layout, renderer};
use iced::{Color, Length, Rectangle, Size, mouse};

use super::Tone;
use crate::{Renderer, Theme};

/// A square SVG in the color of its tone.
pub struct Drawing {
    handle: Handle,
    size: f32,
    tone: Tone,
}

/// Draw `handle` with this width and height.
pub fn drawing(handle: Handle, size: f32, tone: Tone) -> Drawing {
    Drawing { handle, size, tone }
}

impl Meta for Drawing {}

impl<Message> Widget<Message, Theme, Renderer> for Drawing {
    fn size(&self) -> Size<Length> {
        Size::new(self.size.into(), self.size.into())
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, self.size, self.size);
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let color: Color = self.tone.color(theme).map_or(style.text_color, Into::into);
        // The renderers ignore the alpha of an SVG's color, so it is passed as
        // the opacity.
        let drawing = Svg::new(self.handle.clone()).color(color).opacity(color.a);
        renderer.draw_svg(drawing, layout.bounds(), *viewport);
    }
}

#[cfg(test)]
mod tests {
    use crate::component::conversation::Channel;
    use crate::component::{Rank, Tone, glyph, mark};
    use crate::{Element, Theme, Widget, testing, theme};

    #[test]
    fn a_faint_drawing_is_lighter_than_a_muted_one() {
        let theme = Theme::from(&theme::scheme::LIGHT);
        // How bright a pixel just inside the upper edge of the mark is.
        let [muted, faint] = [Tone::Muted, Tone::Faint].map(|tone| {
            let mark: Element<'_, ()> = mark::mark(64.0, tone).boxed();
            let picture = testing::picture(mark, (64.0, 64.0), None, &theme, 1.0);
            picture.pixels[(5 * 64 + 32) * 4]
        });
        assert!(faint > muted + 40, "{faint} beside {muted}");
    }

    /// Which line of pixels to look at: a row or a column, at a fraction of the
    /// size.
    #[derive(Clone, Copy)]
    enum Line {
        Row(f32),
        Column(f32),
    }

    /// The brightness of the pixels on a line through a drawing.
    fn line(drawing: Element<'_, ()>, size: f32, line: Line, scale: f32) -> Vec<u8> {
        let theme = Theme::from(&theme::scheme::LIGHT);
        let picture = testing::picture(drawing, (size, size), None, &theme, scale);
        let side = (size * scale) as usize;
        let at = |part: f32| (part * side as f32) as usize;
        let pixel = |x: usize, y: usize| picture.pixels[(y * side + x) * 4 + 1];
        (0..side)
            .map(|along| match line {
                Line::Row(y) => pixel(along, at(y)),
                Line::Column(x) => pixel(at(x), along),
            })
            .collect()
    }

    /// Whether all of these pixels are either full or empty.
    fn is_sharp(line: &[u8]) -> bool {
        let darkest = *line.iter().min().expect("a line has pixels");
        let lightest = *line.iter().max().expect("a line has pixels");
        assert!(lightest - darkest > 40, "nothing is drawn");
        line.iter()
            .all(|value| value - darkest < 4 || lightest - value < 4)
    }

    #[test]
    fn the_straight_edges_of_the_mark_are_sharp_at_every_usual_scale() {
        for size in [68.0, 84.0, 112.0] {
            for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
                let mark: Element<'_, ()> = mark::mark(size, Tone::Title).boxed();
                let theme = Theme::from(&theme::scheme::LIGHT);
                let whole = testing::picture(mark, (size, size), None, &theme, scale);
                let side = (size * scale) as usize;
                let pixel = |x: usize, y: usize| &whole.pixels[(y * side + x) * 4..][..3];
                let full = pixel(side / 2, side / 20);
                // Halfway along each side, the outermost pixels are full.
                assert_eq!(pixel(side / 2, 0), full, "top, {size} at {scale}");
                assert_eq!(pixel(0, side / 2), full, "left, {size} at {scale}");
                assert_eq!(pixel(side - 1, side / 2), full, "right, {size} at {scale}");
            }
        }
    }

    #[test]
    fn the_straight_edges_of_the_glyphs_are_sharp_at_their_sizes() {
        for scale in [1.0, 2.0, 3.0] {
            for size in [18.0, 20.0, 36.0] {
                for (kind, through) in [
                    // The legs of the lock.
                    (Channel::Private, Line::Row(0.36)),
                    // The lines on the book.
                    (Channel::Rules, Line::Column(0.45)),
                    // The upper edge of the megaphone.
                    (Channel::Announcements, Line::Column(0.3)),
                ] {
                    let glyph = glyph::channel(kind).size(size).tone(Tone::Title);
                    let line = line(glyph.into(), size, through, scale);
                    // The rest of the megaphone is round.
                    let part = &line[..line.len() * 3 / 5];
                    assert!(is_sharp(part), "{kind:?}, {size} at {scale}: {line:?}");
                }
            }
            let rank = |rank, through| {
                let glyph = glyph::rank(rank).size(14.0).tone(Tone::Title);
                line(glyph.into(), 14.0, through, scale)
            };
            let crown = rank(Rank::Owner, Line::Column(0.3));
            // The points of the crown are slanted, so only the part below them
            // is checked.
            assert!(is_sharp(&crown[crown.len() / 2..]), "{scale}: {crown:?}");
            let shield = rank(Rank::Administrator, Line::Row(0.4));
            assert!(is_sharp(&shield), "{scale}: {shield:?}");
        }
    }
}
