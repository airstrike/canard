//! Renderers that the views of a test use one after the other.

use std::cell::RefCell;
use std::ops::{Deref, DerefMut};

use iced::Font;
use iced::advanced::Renderer as _;
use iced::advanced::renderer;
use iced_test::futures::futures::executor;

use crate::Renderer;

thread_local! {
    /// The renderers that no view has now. Each test runs on its own thread,
    /// so no test sees what another one left.
    static IDLE: RefCell<Vec<Renderer>> = const { RefCell::new(Vec::new()) };
}

/// A renderer without a window, which goes to a later view of the same test.
///
/// Making one takes longer than laying out most views. To lay out a view and
/// to have it hear of events only asks a renderer to measure things, so it is
/// as good as new after that. Drawing leaves layers and atlases with pictures
/// in them, where the next one could land elsewhere than in new ones. So a
/// renderer that has drawn is dropped with its view.
pub struct Loan {
    /// Only the drop takes it out.
    renderer: Option<Renderer>,
    has_drawn: bool,
}

impl Loan {
    /// Take a renderer with this default font, or make one if all are in use.
    pub fn new(font: Font) -> Self {
        let idle = IDLE.with_borrow_mut(|idle| {
            let position = idle.iter().position(|it| it.settings().font == font)?;
            Some(idle.swap_remove(position))
        });
        let renderer = idle.unwrap_or_else(|| {
            let settings = renderer::Settings {
                font,
                ..renderer::Settings::default()
            };
            let backend = std::env::var("ICED_TEST_BACKEND").ok();
            let renderer = <Renderer as renderer::Headless>::new(settings, backend.as_deref());
            executor::block_on(renderer).expect("a renderer without a window")
        });
        Self {
            renderer: Some(renderer),
            has_drawn: false,
        }
    }

    /// The renderer to draw with, which no other view gets after that.
    pub fn draw(&mut self) -> &mut Renderer {
        self.has_drawn = true;
        self
    }
}

impl Deref for Loan {
    type Target = Renderer;

    fn deref(&self) -> &Renderer {
        self.renderer.as_ref().expect("only the drop takes it out")
    }
}

impl DerefMut for Loan {
    fn deref_mut(&mut self) -> &mut Renderer {
        self.renderer.as_mut().expect("only the drop takes it out")
    }
}

impl Drop for Loan {
    fn drop(&mut self) {
        let renderer = self.renderer.take().filter(|_| !self.has_drawn);
        if let Some(renderer) = renderer {
            IDLE.with_borrow_mut(|idle| idle.push(renderer));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font;

    fn idle() -> usize {
        IDLE.with_borrow(Vec::len)
    }

    #[test]
    fn a_renderer_goes_to_the_next_view_with_the_same_font() {
        drop(Loan::new(font::BODY));
        assert_eq!(idle(), 1);
        let body = Loan::new(font::BODY);
        assert_eq!(idle(), 0);
        drop(body);
        let default = Loan::new(Font::DEFAULT);
        assert_eq!(default.settings().font, Font::DEFAULT);
        assert_eq!(idle(), 1);
    }

    #[test]
    fn views_at_the_same_time_have_a_renderer_each() {
        let both = [Loan::new(font::BODY), Loan::new(font::BODY)];
        drop(both);
        assert_eq!(idle(), 2);
    }

    #[test]
    fn a_renderer_that_has_drawn_does_not_come_back() {
        let mut loan = Loan::new(font::BODY);
        loan.draw();
        drop(loan);
        assert_eq!(idle(), 0);
    }
}
