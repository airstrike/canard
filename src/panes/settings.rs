//! The bar with the signed-in user, and the settings dialog that its button
//! opens.

mod about;
pub mod account;
mod appearance;
mod notifications;
pub mod previews;
mod tray;
pub mod updates;

pub use appearance::Scope;

use std::time::Instant;

use canard_model::user::User;
use ui::Action;
use ui::component::modal::{self, modal};
use ui::component::switcher::Step;
use ui::component::{button, person, settings, text};
use ui::theme::scheme::{Family, Mode, Part};
use ui::{Element, Widget, icon};

use crate::notification::{self, setting::Change};
use crate::org;
use crate::panes::{avatar, members};
use crate::shortcut;
use crate::update;

/// The messages of the settings.
#[derive(Debug, Clone)]
pub enum Message {
    Open,
    Close,
    /// Open a section.
    Select(Section),
    /// Filter the settings by this text.
    Search(String),
    Account(account::Message),
    Appearance(crate::appearance::Message),
    Notification(Change),
    /// A message about the cache of website previews.
    Previews(previews::Message),
    About(about::Message),
    /// A message about updates of the app.
    Update(update::Message),
    /// A message about the icon in the menu bar.
    Tray(crate::tray::Message),
    /// Open the tab with the themes of a family.
    Themes(Family),
    /// Open or close the color picker for a color.
    Pick {
        part: appearance::Picked,
        is_open: bool,
    },
    /// Show all colors of the custom theme of this mode, or only the main ones.
    More(Mode, bool),
    /// Show or hide the advanced font controls.
    Advanced(bool),
    /// Choose which text to adjust on the Fonts page.
    Scope(Scope),
    Typography(settings::typography::Event),
    /// Cancel signing out.
    Cancel,
    /// Sign out, after the user confirmed it.
    SignOut,
}

/// What the parent has to do.
pub enum Instruction {
    /// Change how the whole app looks.
    Appearance(crate::appearance::Message),
    /// Change a notification setting.
    Notification(Change),
    /// A message about updates of the app.
    Update(update::Message),
    /// A message about the icon in the menu bar.
    Tray(crate::tray::Message),
    /// Drop the website previews that are in memory.
    ForgetSites,
    /// Show the server in the browser.
    OpenInBrowser,
    /// Sign out: remove the account of this org.
    SignOut,
}

/// A page of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    Account,
    App,
    Notifications,
    Previews,
    Theme,
    Fonts,
    About,
}

impl Section {
    const ALL: [Self; 7] = [
        Self::Account,
        Self::App,
        Self::Notifications,
        Self::Previews,
        Self::Theme,
        Self::Fonts,
        Self::About,
    ];

    fn group(self) -> Option<&'static str> {
        match self {
            Self::Account | Self::App | Self::Notifications | Self::Previews => Some("General"),
            Self::Theme | Self::Fonts => Some("Appearance"),
            Self::About => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Account => "Account",
            Self::App => "App",
            Self::Notifications => "Notifications",
            Self::Previews => "Link Previews",
            Self::Theme => "Theme",
            Self::Fonts => "Fonts",
            Self::About => "About",
        }
    }

    /// Whether the name of the section contains this lowercase text.
    fn is_named(self, query: &str) -> bool {
        self.name().to_lowercase().contains(query)
    }

    /// Searching for a page or its group shows the ordinary, unfiltered page.
    fn filter(self, query: &str) -> &str {
        if self.name().eq_ignore_ascii_case(query)
            || self
                .group()
                .is_some_and(|name| name.eq_ignore_ascii_case(query))
        {
            ""
        } else {
            query
        }
    }

    /// The name of the section in saved files.
    pub fn id(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::App => "app",
            Self::Notifications => "notifications",
            Self::Previews => "previews",
            Self::Theme => "theme",
            Self::Fonts => "fonts",
            Self::About => "about",
        }
    }

    /// The section with this id.
    pub fn find(id: &str) -> Option<Self> {
        if id == "appearance" {
            return Some(Self::Theme);
        }
        Self::ALL.into_iter().find(|section| section.id() == id)
    }
}

/// Which section is open, and the text of the search field.
#[derive(Default)]
pub struct State {
    is_open: bool,
    is_asking: bool,
    /// The section that was opened last.
    pub section: Option<Section>,
    query: String,
    /// Whether the user opened a section after the last change of the search.
    has_picked: bool,
    account: account::State,
    about: about::State,
    previews: previews::State,
    appearance: appearance::Opened,
    sample: appearance::Sample,
}

impl State {
    /// Open the settings at the section that was open last, with everything
    /// else reset, so the email address is masked again.
    pub fn open(&mut self) {
        *self = Self {
            is_open: true,
            section: self.section,
            ..Self::default()
        };
    }

    /// Open the settings at a section.
    pub fn open_at(&mut self, section: Section) {
        self.section = Some(section);
        self.open();
    }

    /// Whether the settings dialog is open.
    pub fn is_open(&self) -> bool {
        self.is_open
    }

    /// Close the settings dialog.
    pub fn close(&mut self) {
        self.is_open = false;
    }

    /// Prefer a matching page title without moving the page out of its group.
    fn open_among(&self, sections: &[Section]) -> Option<Section> {
        let last = self.section.unwrap_or_default();
        let query = self.query.trim().to_lowercase();
        if (self.has_picked || query.is_empty()) && sections.contains(&last) {
            return Some(last);
        }
        let mut shown = sections.iter().copied();
        shown
            .clone()
            .find(|it| it.name().eq_ignore_ascii_case(&query))
            .or_else(|| shown.find(|it| it.is_named(&query)))
            .or_else(|| sections.first().copied())
    }

    /// Whether the dialog that confirms signing out is open.
    pub fn is_asking(&self) -> bool {
        self.is_asking
    }

    /// Open the dialog that confirms signing out.
    pub fn ask_sign_out(&mut self) {
        self.is_open = false;
        self.is_asking = true;
    }

    /// React to a message at the time `now`.
    pub fn update(&mut self, message: Message, now: Instant) -> Action<Instruction, Message> {
        match message {
            Message::Open => self.open(),
            Message::Close => self.close(),
            Message::Select(section) => {
                self.section = Some(section);
                self.has_picked = true;
                self.appearance.draft = None;
                // The keyboard can leave the section while a color picker is
                // open.
                if self.appearance.picking.take().is_some() {
                    let released = crate::appearance::Message::Released;
                    return Action::instruction(Instruction::Appearance(released));
                }
            }
            Message::Search(query) => {
                self.query = query;
                self.has_picked = false;
                self.appearance.draft = None;
                self.appearance.hides_matches = false;
            }
            Message::Account(message) => match self.account.update(message) {
                Some(account::Instruction::OpenInBrowser) => {
                    return Action::instruction(Instruction::OpenInBrowser);
                }
                Some(account::Instruction::AskSignOut) => self.ask_sign_out(),
                None => {}
            },
            Message::Appearance(message) => {
                match message {
                    // Open the color picker for the new second color.
                    crate::appearance::Message::Blend(mode) => {
                        let second = appearance::Picked::Theme(mode, Part::Second);
                        self.appearance.picking = Some(second);
                    }
                    crate::appearance::Message::Reset(_, Part::Second) => {
                        self.appearance.picking = None;
                    }
                    // Show the tab with the custom themes, with all colors of
                    // the one that is replaced.
                    crate::appearance::Message::Customize(ref pick) => {
                        self.appearance.family = Some(Family::Canard);
                        if let Some(mode) = pick.mode() {
                            self.appearance.show_more(mode, true);
                        }
                    }
                    _ => {}
                }
                return Action::instruction(Instruction::Appearance(message));
            }
            Message::Notification(change) => {
                return Action::instruction(Instruction::Notification(change));
            }
            Message::Previews(message) => {
                let is_cleared = matches!(message, previews::Message::Clear);
                let task = self.previews.update(message).map(Message::Previews);
                return if is_cleared {
                    Action::task(task).with_instruction(Instruction::ForgetSites)
                } else {
                    Action::task(task)
                };
            }
            Message::About(message) => {
                return self.about.update(message, now).map(Message::About);
            }
            Message::Update(message) => {
                return Action::instruction(Instruction::Update(message));
            }
            Message::Tray(message) => {
                return Action::instruction(Instruction::Tray(message));
            }
            Message::Themes(family) => self.appearance.family = Some(family),
            Message::Pick {
                part,
                is_open: true,
            } => self.appearance.picking = Some(part),
            Message::Pick { part, .. } => {
                // Another color picker may be open by now, so close only this
                // one.
                self.appearance.picking.take_if(|it| *it == part);
                let released = crate::appearance::Message::Released;
                return Action::instruction(Instruction::Appearance(released));
            }
            Message::More(mode, is_open) => self.appearance.show_more(mode, is_open),
            Message::Advanced(is_open) => {
                if Section::Fonts.filter(self.query.trim()).is_empty() {
                    self.appearance.advanced = is_open;
                } else {
                    self.appearance.hides_matches = !is_open;
                }
            }
            Message::Scope(scope) => {
                self.appearance.draft = None;
                self.appearance.scope = scope;
            }
            Message::Typography(event) => {
                if let Some(change) = self.appearance.edit(event) {
                    return Action::instruction(Instruction::Appearance(change));
                }
            }
            Message::Cancel => self.is_asking = false,
            Message::SignOut => {
                self.is_asking = false;
                return Action::instruction(Instruction::SignOut);
            }
        }
        Action::none()
    }
}

/// The settings that are the same for all organizations.
#[derive(Clone, Copy)]
pub struct Shared<'a> {
    pub theme: &'a crate::appearance::State,
    pub notification: &'a notification::State,
    pub update: &'a update::State,
    pub tray: &'a crate::tray::State,
}

/// The bar with the signed-in user. Its button opens the settings.
pub fn view<'a>(
    state: &'a State,
    org: &'a org::Org,
    user: &'a User,
    shared: Shared<'a>,
) -> Element<'a, Message> {
    let gear = modal(
        modal::Size::Large,
        || button::round(icon::settings()),
        state.is_open,
        |open| if open { Message::Open } else { Message::Close },
        move || window(state, org, user, shared),
    );
    let mark = updates::mark(shared.update).map(|it| it.map(Message::Update).boxed());
    let question = modal::floating(modal::Size::Small, state.is_asking, Message::Cancel, || {
        let who = text::small(format!("Signed in as {}", org.account.email));
        modal::form(
            format!("Sign out of {}?", org.name()),
            text::broken(who),
            None,
            vec![
                button::secondary("Cancel").on_press(Message::Cancel).into(),
                button::danger("Sign Out").on_press(Message::SignOut).into(),
            ],
        )
    });
    let presence = members::presence(org, user.id);
    let controls = mark.into_iter().chain([gear, question]).collect();
    if shared.theme.is_compact {
        return person::compact(presence, controls);
    }
    person::bar(
        user.id,
        &user.full_name,
        avatar::picture(&org.avatar_cache, user.id),
        presence,
        controls,
    )
}

fn row<'a, M>(words: impl Into<String>, content: impl Into<Element<'a, M>>) -> Row<'a, M> {
    Row {
        words: words.into().to_lowercase(),
        content: content.into(),
    }
}

/// The rows of a section that match the search.
fn found<'a>(
    state: &'a State,
    org: &'a org::Org,
    user: &'a User,
    shared: Shared<'a>,
    section: Section,
) -> Vec<Row<'a, Message>> {
    let theme = shared.theme;
    let query = state.query.trim().to_lowercase();
    let query = section.filter(&query);
    let rows: Vec<Row<'a, Message>> = match section {
        Section::Account => account::rows(&state.account, org, user)
            .into_iter()
            .map(|row| row.map(Message::Account))
            .collect(),
        Section::App => {
            let tray = tray::rows(shared.tray).into_iter();
            let mut rows = appearance::chat(theme);
            rows.extend(tray.map(|row| row.map(Message::Tray)));
            rows.push(appearance::rendering(theme));
            rows
        }
        Section::Notifications => notifications::rows(shared.notification)
            .into_iter()
            .map(|row| row.map(Message::Notification))
            .collect(),
        Section::Previews => previews::rows(theme, &state.previews).into(),
        Section::Theme => appearance::theme(theme, &state.appearance, &state.sample, query),
        Section::Fonts => appearance::fonts(theme, &state.appearance, &state.sample, query),
        Section::About => about::rows(&state.about)
            .into_iter()
            .map(|row| row.map(Message::About))
            .chain(
                updates::rows(shared.update)
                    .into_iter()
                    .map(|row| row.map(Message::Update)),
            )
            .collect(),
    };
    // If the search matches the name of a section, all of its rows are shown.
    let is_named = section.is_named(query);
    rows.into_iter()
        .filter(|row| is_named || row.words.contains(query))
        .collect()
}

/// Keep the sidebar and keyboard order stable as sections drop out of a search.
fn shown<'a>(state: &State, found: impl Fn(Section) -> Vec<Row<'a, Message>>) -> Vec<Section> {
    if state.query.trim().is_empty() {
        return Section::ALL.to_vec();
    }
    Section::ALL
        .into_iter()
        .filter(|section| !found(*section).is_empty())
        .collect()
}

/// The message that opens the previous or next section of those that are shown.
/// `None` if the settings are closed or there is no other section.
pub fn next(state: &State, org: &org::Org, shared: Shared<'_>, step: Step) -> Option<Message> {
    let user = org.self_user.as_ref().filter(|_| state.is_open)?;
    let sections = shown(state, |it| found(state, org, user, shared, it));
    let open = state.open_among(&sections);
    let at = sections.iter().position(|it| Some(*it) == open);
    let next = shortcut::next(&vec![true; sections.len()], at, step)?;
    sections.get(next).copied().map(Message::Select)
}

fn window<'a>(
    state: &'a State,
    org: &'a org::Org,
    user: &'a User,
    shared: Shared<'a>,
) -> Element<'a, Message> {
    let found = move |section| found(state, org, user, shared, section);
    let sections = shown(state, found);
    let open = state.open_among(&sections);
    let list = sections
        .into_iter()
        .map(|section| {
            let icon = match section {
                Section::Account => icon::user,
                Section::App => icon::settings,
                Section::Notifications => icon::bell,
                Section::Previews => icon::link,
                Section::Theme => icon::palette,
                Section::Fonts => icon::type_face,
                Section::About => icon::info,
            };
            let is_open = open == Some(section);
            let entry = settings::section(icon, section.name(), is_open, Message::Select(section));
            match section.group() {
                Some(group) => entry.group(group),
                None => entry.separate(),
            }
        })
        .collect();
    settings::window(
        settings::Person {
            id: user.id,
            name: &user.full_name,
            picture: avatar::picture(&org.avatar_cache, user.id),
        },
        &state.query,
        Message::Search,
        list,
        open.map_or("Settings", Section::name),
        move || match open {
            Some(section) => found(section).into_iter().map(|row| row.content).collect(),
            None => vec![settings::nothing()],
        },
    )
}

/// A row of a section, with the text that a search matches.
struct Row<'a, M> {
    words: String,
    content: Element<'a, M>,
}

impl<'a, M: 'a> Row<'a, M> {
    /// Map the messages of the row to those of the settings.
    fn map<N: 'static>(self, f: impl Fn(M) -> N + 'a) -> Row<'a, N> {
        Row {
            words: self.words,
            content: self.content.map(f).boxed(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_the_text_scope_discards_unfinished_input_and_ignores_a_late_blur() {
        use settings::typography::Event;
        use ui::font::typography::Field;

        let mut state = State::default();
        let now = Instant::now();
        assert_eq!(state.appearance.scope, Scope::Messages);
        let draft = Event::Typed(Field::MessageSize, "1".into());
        let _ = state.update(Message::Typography(draft), now);
        assert!(state.appearance.draft.is_some());
        for open in [false, true] {
            let _ = state.update(Message::Advanced(open), now);
            assert_eq!(state.appearance.advanced, open);
            assert!(state.appearance.draft.is_some());
        }
        let _ = state.update(Message::Scope(Scope::Code), now);
        assert!(state.appearance.draft.is_none());
        let blur = Event::Done(Field::MessageSize);
        assert!(
            state
                .update(Message::Typography(blur), now)
                .instruction
                .is_none()
        );
        assert_eq!(state.appearance.scope, Scope::Code);
    }

    #[test]
    fn another_section_closes_the_color_picker() {
        let mut state = State::default();
        let part = appearance::Picked::Theme(Mode::Dark, Part::First);
        let pick = Message::Pick {
            part,
            is_open: true,
        };
        let _ = state.update(pick, Instant::now());
        assert!(state.appearance.picking.is_some());
        let select = Message::Select(Section::About);
        let action = state.update(select, Instant::now());
        assert!(state.appearance.picking.is_none());
        assert!(matches!(
            action.instruction,
            Some(Instruction::Appearance(
                crate::appearance::Message::Released
            ))
        ));
    }
}
