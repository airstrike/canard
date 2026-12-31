#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod appearance;
mod auth;
mod avatar;
mod cache;
mod canard;
mod directory;
mod edition;
mod embeds;
#[cfg(test)]
mod fixture;
mod home;
mod instance;
mod logo;
mod menubar;
mod notification;
mod org;
mod panes;
mod placement;
mod session;
mod shortcut;
mod storage;
mod switcher;
#[cfg_attr(
    any(test, not(target_os = "macos")),
    allow(dead_code, reason = "only the icon on macOS reports clicks")
)]
mod tray;
mod update;
mod visit;

use canard::Canard;
use instance::Instance;
use ui::runtime::window;
use ui::{Element, font, runtime};

fn main() -> runtime::Result {
    update::start();
    tracing_subscriber::fmt()
        .with_env_filter("canard=debug")
        .init();
    let Some(instance) = Instance::start() else {
        return Ok(());
    };

    let saved = appearance::load();
    let settings = runtime::renderer::settings(saved.uses_software);
    let start = move || Canard::new(saved.clone(), &instance);
    runtime::daemon(start, Canard::update, view)
        .settings(settings)
        .subscription(Canard::subscription)
        .title(edition::NAME)
        .theme(|canard: &Canard, _: window::Id| canard.theme())
        .fonts(font::FILES)
        .font(font::BODY)
        .menu(|canard, _| canard.menu())
        .run()
}

/// Canard has a single window, so its id doesn't matter.
fn view(canard: &Canard, _window: window::Id) -> Element<'_, canard::Message> {
    canard.view()
}
