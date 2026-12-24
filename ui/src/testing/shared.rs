//! Renderers that the views of a test reuse.

use std::cell::RefCell;
use std::ops::{Deref, DerefMut};

use iced::Font;
use iced::advanced::Renderer as _;
use iced::advanced::renderer;
use iced_test::futures::futures::executor;

use crate::Renderer;

thread_local! {
    /// The renderers that no view uses at the moment. Each test runs on its own
    /// thread, so tests don't share renderers.
    static IDLE: RefCell<Vec<Renderer>> = const { RefCell::new(Vec::new()) };
}

/// A renderer without a window, which later views of the same test can reuse.
///
/// Creating one takes longer than the layout of most views. Layout and events
/// only use a renderer to measure text, so it can be reused after that. Drawing
/// leaves layers and image atlases in it, where the next picture could end up
/// at another position than in a new renderer. So a renderer that has drawn is
/// dropped with its view.
pub struct Shared {
    /// `Some` until the drop.
    renderer: Option<Renderer>,
    has_drawn: bool,
}

impl Shared {
    /// Take an idle renderer with this default font, or create one.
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

    /// The renderer to draw with. It isn't reused after that.
    pub fn draw(&mut self) -> &mut Renderer {
        self.has_drawn = true;
        self
    }
}

impl Deref for Shared {
    type Target = Renderer;

    fn deref(&self) -> &Renderer {
        self.renderer.as_ref().expect("only the drop takes it out")
    }
}

impl DerefMut for Shared {
    fn deref_mut(&mut self) -> &mut Renderer {
        self.renderer.as_mut().expect("only the drop takes it out")
    }
}

impl Drop for Shared {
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
        drop(Shared::new(font::BODY));
        assert_eq!(idle(), 1);
        let body = Shared::new(font::BODY);
        assert_eq!(idle(), 0);
        drop(body);
        let default = Shared::new(Font::DEFAULT);
        assert_eq!(default.settings().font, Font::DEFAULT);
        assert_eq!(idle(), 1);
    }

    #[test]
    fn views_at_the_same_time_have_a_renderer_each() {
        let both = [Shared::new(font::BODY), Shared::new(font::BODY)];
        drop(both);
        assert_eq!(idle(), 2);
    }

    #[test]
    fn a_renderer_that_has_drawn_does_not_come_back() {
        let mut shared = Shared::new(font::BODY);
        shared.draw();
        drop(shared);
        assert_eq!(idle(), 0);
    }
}
