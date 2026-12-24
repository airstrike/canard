// On Windows, release builds don't open a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod appearance;
mod auth;
mod cache;
mod canard;
mod directory;
mod edition;
mod embeds;
#[cfg(test)]
mod fixture;
mod home;
mod menubar;
mod notification;
mod org;
mod picture;
mod placement;
mod portrait;
mod session;
mod shortcut;
mod storage;
mod switcher;
mod update;
mod visit;

use canard::Canard;
use ui::content::markdown;
use ui::{font, runtime};

fn main() -> runtime::Result {
    update::start();
    tracing_subscriber::fmt()
        .with_env_filter("canard=debug")
        .init();

    markdown::warm_up();

    runtime::application(Canard::new, Canard::update, Canard::view)
        .subscription(Canard::subscription)
        .title(edition::NAME)
        .theme(Canard::theme)
        .fonts(font::FILES)
        .font(font::BODY)
        .window(runtime::window::settings(placement::State::load().last()))
        .menu(Canard::menu)
        .run()
}
