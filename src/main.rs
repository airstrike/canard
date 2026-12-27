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
mod update;
mod visit;

use canard::Canard;
use ui::{font, runtime};

fn main() -> runtime::Result {
    update::start();
    tracing_subscriber::fmt()
        .with_env_filter("canard=debug")
        .init();

    let saved = appearance::load();
    let backend = runtime::renderer::backend(saved.uses_software);
    let start = move || Canard::new(saved.clone());
    runtime::application(start, Canard::update, Canard::view)
        .backend(backend)
        .subscription(Canard::subscription)
        .title(edition::NAME)
        .theme(Canard::theme)
        .fonts(font::FILES)
        .font(font::BODY)
        .window(runtime::window::settings(placement::State::load().last()))
        .menu(Canard::menu)
        .run()
}
