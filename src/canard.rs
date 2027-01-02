//! The root of the app: its state, updates and view, with all organizations and
//! the open screen.

#[cfg(target_os = "macos")]
mod minimizing;
mod navigation;

use std::time::Duration;

use canard_client::Client;
use canard_client::Secret;
use canard_client::event_queue;
use ui::component::switcher::Step;
use ui::component::{
    self, anchor, composer, context, modal, notice, organization, people, shortcuts, window,
};
use ui::content::markdown;
use ui::runtime::{self, Subscription, Task, device, event, menu, time};
use ui::theme::scheme::Mode;
use ui::{Element, Theme, Widget};

use crate::appearance;
use crate::auth;
use crate::cache;
use crate::edition;
use crate::embeds;
use crate::home;
use crate::instance::Instance;
use crate::logo;
use crate::menubar;
use crate::notification::{self, delivery};
use crate::org;
use crate::panes::chat::{self, Base};
use crate::panes::context::dialog;
use crate::panes::settings;
use crate::panes::{self, Panes};
use crate::placement;
use crate::session;
use crate::shortcut;
use crate::switcher;
use crate::tray;
use crate::update;
use crate::update::installation::Obstacle;
use crate::visit;

/// A message of the root app.
#[derive(Debug, Clone)]
#[expect(
    clippy::large_enum_variant,
    reason = "only the start of a connection is large, and few messages wait at once"
)]
pub enum Message {
    Auth(auth::Message),
    Org {
        id: org::Id,
        msg: org::Message,
    },
    EventQueue {
        id: org::Id,
        signal: event_queue::Signal,
    },
    SelectOrg(usize),
    Home(home::Message),
    Back,
    Forward,
    /// The user pressed a keyboard shortcut.
    Shortcut(shortcut::Action),
    Switcher(switcher::Message),
    /// Close the dialog with the keyboard shortcuts.
    CloseShortcuts,
    /// Open the menu of the organization at this position.
    OpenMenu(usize),
    AddAccount,
    /// The system opened a `zulip://` address with the app. It is a [`Secret`]
    /// because it can contain an API key.
    UrlReceived(Secret),
    Appearance(appearance::Message),
    Notification(notification::Message),
    /// A message of the updater.
    Update(update::Message),
    Menu(menubar::Message),
    /// A message about the icon in the menu bar.
    Tray(tray::Message),
    /// Bring the window to the front, because the user started Canard again.
    Present,
    /// A minute passed, or 2 seconds while a message is being sent.
    Tick,
    /// The window got or lost the keyboard focus.
    Focused(bool),
    /// The window was moved or resized, or the user wants to close it.
    Placement(placement::Message),
    /// A new window is there.
    Opened(runtime::window::Id),
    /// macOS starts to minimize the window, or has minimized it.
    Minimizing(bool),
    /// A window has closed.
    Closed,
    /// Close the error about the saved accounts.
    CloseError,
    /// The highlighter for Rust has loaded, so the window is drawn again with
    /// the colors of code.
    HighlighterLoaded,
}

/// The state of the whole app.
pub struct Canard {
    screen: Screen,
    orgs: Vec<org::Org>,
    active_org: usize,
    /// The Direct Messages page, with the conversations of all organizations.
    home: home::State,
    /// The quick switcher, while it is open.
    switcher: Option<switcher::State>,
    /// Whether the dialog with the keyboard shortcuts is open.
    is_listing: bool,
    /// The id that the next added organization gets.
    next_id: u64,
    /// The current Unix time, updated every minute. Views use it for relative
    /// times.
    now: i64,
    /// The open window, or the one that is about to open. `None` as soon as the
    /// user closes it, even if it is still there for a moment.
    window: Option<runtime::window::Id>,
    /// Whether the window has the keyboard focus, or was asked for. New messages
    /// are only marked as read while it has the focus.
    focus: Focus,
    /// Whether macOS is minimizing the window. It can't be restored before that
    /// has ended.
    is_minimizing: bool,
    appearance: appearance::State,
    visits: visit::Visits,
    history: navigation::History,
    /// The saved position and size of the window.
    placement: placement::State,
    notification: notification::State,
    update: update::State,
    /// The "Check for Updates" item in the macOS app menu.
    update_item: menubar::UpdateItem,
    /// The icon in the menu bar. While it is shown, the app keeps running
    /// without a window.
    tray: tray::State,
    /// The target of a clicked notification whose organization is still
    /// connecting. It is opened after that.
    pending: Option<notification::target::Target>,
    /// The error about the saved accounts that is shown above the page, until
    /// the user closes it.
    error: Option<&'static str>,
    /// Accounts that signed out but couldn't be removed from the accounts file
    /// yet.
    removed: Vec<session::Account>,
}

impl Canard {
    /// Start the app with the saved accounts, or with the login screen if there
    /// are none.
    pub fn new(saved: appearance::Saved, instance: &Instance) -> (Self, Task<Message>) {
        let session::Saved { accounts, error } = session::open();
        let error = error.map(|error| match error {
            session::Error::Damaged => "Your saved accounts were damaged. Sign in again.",
            session::Error::Unreadable => "Couldn't read your saved accounts.",
        });
        let (notification, notices) = notification::State::start();
        let (history, swipes) = navigation::History::start();
        let (update, waited) = update::State::start();
        let (update_item, listed) = menubar::UpdateItem::new();
        let (tray, clicks) = tray::State::start();
        #[cfg(target_os = "macos")]
        let minimizing = minimizing::changes();
        #[cfg(not(target_os = "macos"))]
        let minimizing = Task::none();
        // If something else installs updates, such as a package manager, the
        // item stays hidden.
        let listed = match update.obstacle() {
            Some(Obstacle::Unmanaged) => Task::none(),
            _ => listed,
        };
        let mut appearance = appearance::State::from(saved);
        let start = Task::batch([
            appearance.start().map(Message::Appearance),
            device::mode().map(device_mode),
            notices.map(Message::Notification),
            swipes,
            waited.map(Message::Update),
            listed.map(Message::Menu),
            clicks.map(Message::Tray),
            minimizing.map(Message::Minimizing),
            instance.starts().map(|()| Message::Present),
            markdown::load().map(|()| Message::HighlighterLoaded),
        ]);

        let mut canard = Self {
            screen: Screen::Main,
            orgs: Vec::with_capacity(accounts.len()),
            active_org: 0,
            home: home::State::default(),
            switcher: None,
            is_listing: false,
            next_id: 0,
            now: panes::chat::time::now(),
            window: None,
            focus: Focus::Lost,
            is_minimizing: false,
            appearance,
            visits: visit::Visits::load(),
            history,
            placement: placement::State::load(),
            notification,
            update,
            update_item,
            tray,
            pending: None,
            error,
            removed: Vec::new(),
        };
        // The focus needs the window, so all other tasks run after it has
        // opened.
        let (_, opened) = canard.open();
        if accounts.is_empty() {
            let auth = auth::Auth::new();
            let focus = auth.focus().map(Message::Auth);
            canard.screen = Screen::Auth(auth);
            return (canard, opened.chain(Task::batch([start, focus])));
        }

        let mut tasks: Vec<Task<Message>> = accounts
            .into_iter()
            .map(|account| canard.add_org(account))
            .collect();
        tasks.push(start);
        canard.active_org = canard
            .orgs
            .iter()
            .position(|org| canard.visits.is_last(&org.account))
            .unwrap_or(0);
        let open = canard.orgs.iter().find_map(|org| {
            let people = canard.visits.conversation(&org.account)?.clone();
            Some(home::Conversation {
                org: org.id,
                people,
            })
        });
        canard.home = home::State::new(canard.visits.is_home, open);
        canard.home.check(&canard.orgs);
        tasks.push(canard.align());
        canard.remember();

        (canard, opened.chain(Task::batch(tasks)))
    }

    /// Open the window where it was last.
    fn open(&mut self) -> (runtime::window::Id, Task<Message>) {
        let (id, opened) = runtime::window::open(self.placement.last());
        self.window = Some(id);
        self.is_minimizing = false;
        (id, opened.chain(Task::done(Message::Opened(id))))
    }

    /// Add the org of a saved account and start its event queue. If an org
    /// already uses that account, it gets the new API key and keeps its drafts
    /// and the messages that are being sent. Does NOT touch `self.active_org`
    /// or `self.screen`; callers handle those.
    fn add_org(&mut self, account: session::Account) -> Task<Message> {
        let (org, restored) = if let Some(position) = self.position(&account) {
            let org = &mut self.orgs[position];
            org.renew(account);
            (org, Task::none())
        } else {
            let id = org::Id(self.next_id);
            self.next_id += 1;
            let mut org = org::Org::new(id, account);
            org.visited = self.visits.place(&org.account).cloned();
            let restored = Task::batch([
                org.revisit(),
                org.emoji.restore(&org.client).map(org::Message::Emoji),
            ]);
            let restored = restored.map(move |msg| Message::Org { id, msg });
            (self.orgs.push_mut(org), restored)
        };
        let (task, handle) = start_event_queue(&org.client, org.id).abortable();
        org.queue = Some(handle.abort_on_drop());
        Task::batch([task, restored])
    }

    /// The position of the org that uses this account.
    fn position(&self, account: &session::Account) -> Option<usize> {
        self.orgs
            .iter()
            .position(|org| org.account.is_same(account))
    }

    /// Save an account and open its org.
    fn sign_in(&mut self, account: session::Account) -> Task<Message> {
        self.active_org = self.position(&account).unwrap_or(self.orgs.len());
        let mut accounts = self.accounts();
        match accounts.get_mut(self.active_org) {
            Some(old) => old.clone_from(&account),
            None => accounts.push(account.clone()),
        }
        self.removed.retain(|removed| !removed.is_same(&account));
        self.keep_accounts(
            &accounts,
            "Couldn't save your account. You'll have to sign in again next time.",
        );
        self.screen = Screen::Main;
        self.home.leave();
        self.add_org(account)
    }

    fn accounts(&self) -> Vec<session::Account> {
        self.orgs.iter().map(|org| org.account.clone()).collect()
    }

    /// Save `accounts`, and remove those in `self.removed` from the file.
    /// Shows `failure` as the error if that fails.
    fn keep_accounts(&mut self, accounts: &[session::Account], failure: &'static str) {
        self.error = match session::keep(accounts, &self.removed) {
            Ok(error) => {
                self.removed.clear();
                error.map(|_| "Your accounts file was damaged and has been replaced.")
            }
            Err(err) => {
                tracing::error!("Failed to save the accounts: {err}");
                Some(failure)
            }
        };
    }

    /// Remove an org with its account and everything that is saved for it.
    fn sign_out(&mut self, id: org::Id) {
        let Some(position) = self.orgs.iter().position(|org| org.id == id) else {
            return;
        };
        // Removing the org also stops its event queue and its downloads.
        let org::Org {
            account, client, ..
        } = self.orgs.remove(position);
        self.home.forget(id);
        self.removed.push(account.clone());
        self.keep_accounts(
            &self.accounts(),
            "Couldn't remove your account from this computer.",
        );
        cache::forget(&account);
        org::disk::forget(&account);
        // Images and emoji are saved per server, so other accounts on it still
        // need them.
        let is_same = |one: &str, other: &str| {
            cache::filename_for(one).eq_ignore_ascii_case(&cache::filename_for(other))
        };
        let mut others = self.orgs.iter();
        if !others.any(|org| is_same(&org.account.server_url, &account.server_url)) {
            logo::forget(&account.server_url);
        }
        let mut others = self.orgs.iter();
        if !others.any(|org| is_same(org.client.base_url(), client.base_url())) {
            org::emoji::forget(client.base_url());
        }
        self.visits.forget(&account);
        self.visits.save();
        if position < self.active_org {
            self.active_org -= 1;
        }
        self.active_org = self.active_org.min(self.orgs.len().saturating_sub(1));
        if self.orgs.is_empty() {
            self.screen = Screen::Auth(auth::Auth::new());
        }
    }

    /// The position of the organization whose panes are shown. If a direct
    /// conversation is open, it is the organization of that conversation. The
    /// People page belongs to no organization, so there it is any one that is
    /// connected and knows its signed-in user.
    fn active(&self) -> usize {
        if let Some(open) = self.home.shown() {
            let position = self.orgs.iter().position(|org| org.id == open.org);
            return position.unwrap_or(self.active_org);
        }
        let is_known = |org: &org::Org| org.self_user.is_some() && org.panes.is_some();
        if !self.home.is_people() || self.orgs.get(self.active_org).is_some_and(is_known) {
            return self.active_org;
        }
        let known = self.orgs.iter().position(is_known);
        known.unwrap_or(self.active_org)
    }

    /// The open conversation with its organization. People, Recent and Feed
    /// have no open conversation.
    fn place(&self) -> Option<(&org::Org, chat::Place)> {
        if self.home.is_people() {
            return None;
        }
        let org = self.orgs.get(self.active())?;
        let place = org.panes.as_ref()?.place()?;
        Some((org, place))
    }

    /// The open conversation as a target, so that the switcher can leave it out.
    fn target(&self) -> Option<switcher::Target> {
        let (org, place) = self.place()?;
        Some(switcher::Target {
            org: org.id,
            place: Some(place),
        })
    }

    /// Close menus and dialogs so that another dialog can open. Returns `false`
    /// if that isn't possible: on the login screen, or while a dialog waits for
    /// an answer.
    fn make_room(&mut self) -> bool {
        let is_asking =
            |panes: &Panes| panes.context.dialog().is_some() || panes.settings.is_asking();
        let mut all_panes = self.orgs.iter().filter_map(|org| org.panes.as_ref());
        if !matches!(self.screen, Screen::Main) || all_panes.any(is_asking) {
            return false;
        }
        self.switcher = None;
        self.is_listing = false;
        self.home.close_picker();
        for panes in self.orgs.iter_mut().filter_map(|org| org.panes.as_mut()) {
            panes.context.close();
        }
        true
    }

    /// Open or close the dialog with the keyboard shortcuts.
    fn list(&mut self) {
        let is_listing = self.is_listing;
        self.is_listing = self.make_room() && !is_listing;
    }

    /// Open or close the quick switcher.
    fn switch(&mut self) -> Task<Message> {
        let is_asking = self.switcher.take().is_some();
        if is_asking || !self.make_room() {
            return Task::none();
        }
        let open = self.target();
        self.switcher = Some(switcher::State::new(
            &self.orgs,
            &self.visits,
            open.as_ref(),
        ));
        let topics = switcher::load(&mut self.orgs);
        topics.map(|(id, message)| Message::Org {
            id,
            msg: org::Message::Panes(panes::Message::Sidebar(message)),
        })
    }

    /// Go to a conversation or an organization, as a click in the sidebar does,
    /// and focus the composer. Closes whatever covers the conversation.
    fn go(&mut self, target: switcher::Target) -> Task<Message> {
        let switcher::Target { org: id, place } = target;
        let Some(position) = self.orgs.iter().position(|org| org.id == id) else {
            return Task::none();
        };
        for panes in self.orgs.iter_mut().filter_map(|org| org.panes.as_mut()) {
            panes.uncover();
        }
        let visit = match place {
            None => return self.handle(Message::SelectOrg(position)),
            Some(chat::Place::Direct(people)) => {
                let conversation = home::Conversation { org: id, people };
                let opened = self.handle(Message::Home(home::Message::Open(conversation)));
                let shown = home::reveal(&self.home, &self.orgs).map(Message::Home);
                return Task::batch([opened, shown]);
            }
            Some(place) => panes::Message::Visit(place),
        };
        self.visit(position, visit)
    }

    /// Follow a conversation or activity in this organization.
    fn visit(&mut self, position: usize, visit: panes::Message) -> Task<Message> {
        self.active_org = position;
        self.home.leave();
        let id = self.orgs[position].id;
        let opened = self.handle(Message::Org {
            id,
            msg: org::Message::Panes(visit),
        });
        let panes = self.orgs[position].panes.as_ref();
        if panes.is_some_and(|panes| panes.sidebar.activity.is_some()) {
            return opened;
        }
        let pane = panes.map_or(chat::Pane::Main, |panes| panes.chat.pane());
        Task::batch([opened, window::reveal_open(), write(pane)])
    }

    /// Whether a dialog or another overlay covers the conversation, or the
    /// login screen is shown.
    fn is_covered(&self) -> bool {
        let mut all_panes = self.orgs.iter().filter_map(|org| org.panes.as_ref());
        !matches!(self.screen, Screen::Main)
            || self.switcher.is_some()
            || self.is_listing
            || self.home.picker().is_some()
            || all_panes.any(Panes::is_covered)
    }

    /// Go to the previous or next section of the settings, if they are open and
    /// nothing else is on top of them.
    fn section(&mut self, step: Step) -> Task<Message> {
        let mut all_panes = self.orgs.iter().filter_map(|org| org.panes.as_ref());
        if !matches!(self.screen, Screen::Main)
            || self.switcher.is_some()
            || self.is_listing
            || self.home.picker().is_some()
            || all_panes.any(Panes::has_overlay)
        {
            return Task::none();
        }
        let next = self.orgs.get(self.active()).and_then(|org| {
            let state = &org.panes.as_ref()?.settings;
            let next = settings::next(state, org, self.shared(), step)?;
            Some((org.id, next))
        });
        next.map_or_else(Task::none, |(id, next)| {
            self.handle(Message::Org {
                id,
                msg: org::Message::Panes(panes::Message::Settings(next)),
            })
        })
    }

    /// Go to the previous or next conversation in the sidebar. With
    /// `only_unread`, skips those without unread messages.
    fn step(&mut self, step: Step, only_unread: bool) -> Task<Message> {
        let target = if self.home.is_shown() {
            let next = home::next(&self.home, &self.orgs, step, only_unread);
            next.map(|it| (it.org, chat::Place::Direct(it.people)))
        } else {
            let org = self.orgs.get(self.active_org);
            org.and_then(|org| {
                let panes = org.panes.as_ref()?;
                let (sidebar, open) = (&panes.sidebar, panes.place());
                let next = panes::sidebar::next(sidebar, org, open.as_ref(), step, only_unread)?;
                Some((org.id, next))
            })
        };
        target.map_or_else(Task::none, |(org, place)| {
            let place = Some(place);
            self.go(switcher::Target { org, place })
        })
    }

    /// Save which places are open, so that the next start restores them.
    fn remember(&mut self) {
        let mut visits = self.visits.clone();
        if let Some(org) = self.orgs.get(self.active_org) {
            visits.enter(&org.account);
        }
        if let Some(panes) = self
            .orgs
            .get(self.active())
            .and_then(|it| it.panes.as_ref())
        {
            visits.section = panes.settings.section.or(visits.section);
            visits.hides_profile = panes.profile.is_hidden;
        }
        visits.is_home = self.home.is_shown();
        if let Some((org, place)) = self.place() {
            visits.record(&org.account, &place, self.now);
        }
        visits.set_direct(self.home.open().and_then(|open| {
            let org = self.orgs.iter().find(|org| org.id == open.org)?;
            Some((&org.account, &open.people))
        }));
        for org in &mut self.orgs {
            if let Some(spot) = org.spot() {
                visits.open(&org.account, spot);
            }
            // These settings are shared by all organizations.
            if let Some(panes) = &mut org.panes {
                panes.settings.section = visits.section;
                panes.profile.is_hidden = visits.hides_profile;
            }
        }
        if !visits.is_saved_like(&self.visits) {
            visits.save();
            self.visits = visits;
        }
    }

    /// Handle a message, and then update everything that depends on the open
    /// conversation: the read state, the notifications and the saved places.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        // A click on the icon in the menu bar does the same as the red button if
        // the window has the focus or was asked for.
        let message = match (message, self.window) {
            (Message::Tray(tray::Message::Toggle), Some(id)) if self.focus != Focus::Lost => {
                Message::Placement(placement::Message::Closing(id))
            }
            (message, _) => message,
        };
        // The user asked for the window with these.
        let is_asked = matches!(
            message,
            Message::Present
                | Message::Tray(tray::Message::Toggle | tray::Message::Open)
                | Message::Notification(notification::Message::Delivery(delivery::Event::Opened(
                    _
                )))
        );
        // What these open can't be seen without a window.
        let needs_window = matches!(
            message,
            Message::UrlReceived(_)
                | Message::Menu(
                    menubar::Message::Settings
                        | menubar::Message::CheckForUpdates
                        | menubar::Message::AddOrganization
                        | menubar::Message::Shortcuts
                )
        );
        let is_wanted = is_asked || (needs_window && self.window.is_none());
        if is_wanted && self.focus == Focus::Lost {
            self.focus = Focus::Requested;
        }
        let presented = match self.window {
            Some(id) if is_wanted && !self.is_minimizing => runtime::window::present(id),
            None if is_wanted => {
                let focus = match &self.screen {
                    Screen::Auth(auth) => auth.focus().map(Message::Auth),
                    Screen::Main => Task::none(),
                };
                let (id, opened) = self.open();
                opened.chain(runtime::window::present(id)).chain(focus)
            }
            _ => Task::none(),
        };
        let origin = self.departure(&message);
        let before: Vec<_> = self
            .orgs
            .iter()
            .map(|org| (org.id, org.base().cloned()))
            .collect();
        let task = self.handle(message);
        self.home.check(&self.orgs);
        if self.switcher.is_some() {
            let open = self.target();
            if let Some(switcher) = &mut self.switcher {
                switcher.follow(&self.orgs, &self.visits, open.as_ref());
            }
        }
        let went = self.follow(&before);
        let aligned = self.align();
        let arranged = self.arrange();
        self.arrive(origin);
        let read = self.read();
        self.notification.refresh(&self.orgs);
        self.remember();
        self.update_item.enable(self.organization().is_some());
        let left = self.leave();
        // Scrolling and the focus need the window.
        presented.chain(Task::batch([task, went, aligned, arranged, read, left]))
    }

    /// Quit to install an update if the user asked for that, as soon as no
    /// message is being sent. Drafts are saved first and restored after the
    /// restart.
    fn leave(&mut self) -> Task<Message> {
        if !self.update.is_leaving() || self.orgs.iter().any(org::Org::is_sending) {
            return Task::none();
        }
        match self.orgs.iter().try_for_each(org::Org::keep_unsent) {
            Ok(()) if self.update.replace() => return runtime::exit(),
            Ok(()) => {}
            Err(error) => {
                tracing::error!("Drafts were not saved: {}", error.kind());
                self.update.cancel(update::Refusal::Drafts);
            }
        }
        self.orgs.iter().for_each(org::Org::drop_unsent);
        Task::none()
    }

    /// Switch between the Direct Messages page and an organization if a message
    /// opened a direct conversation or left one for a channel, as "Message" in
    /// the menu of a user does. `before` has the open conversation of each
    /// organization before that message.
    fn follow(&mut self, before: &[(org::Id, Option<Base>)]) -> Task<Message> {
        for (position, org) in self.orgs.iter().enumerate() {
            let Some((_, old)) = before.iter().find(|(id, _)| *id == org.id) else {
                continue;
            };
            match (old, org.base()) {
                (old, Some(Base::Direct(people))) if old.as_ref() != org.base() => {
                    self.home.go_to(home::Conversation {
                        org: org.id,
                        people: people.clone(),
                    });
                    return write(chat::Pane::Main);
                }
                (Some(Base::Direct(_)), Some(Base::Channel(_)))
                    if self.home.shown().is_some_and(|it| it.org == org.id) =>
                {
                    self.home.leave();
                    self.active_org = position;
                    return Task::none();
                }
                _ => {}
            }
        }
        Task::none()
    }

    /// Make the shown organization open the selected direct conversation, or
    /// return to its channel if none is selected.
    fn align(&mut self) -> Task<Message> {
        let open = self.home.shown().cloned();
        let position = match &open {
            Some(open) => self.orgs.iter().position(|org| org.id == open.org),
            None if self.home.is_people() => None,
            None => Some(self.active_org),
        };
        let Some(org) = position.and_then(|it| self.orgs.get_mut(it)) else {
            return Task::none();
        };
        let id = org.id;
        let aligned = match open {
            Some(open) => org.open_direct(&open.people),
            None => org.leave_direct(),
        };
        aligned.map(move |msg| Message::Org { id, msg })
    }

    /// Switch each open channel to its own layout, chat or forum.
    fn arrange(&mut self) -> Task<Message> {
        let arranged = self.orgs.iter_mut().map(|org| {
            let id = org.id;
            org.arrange_channel()
                .map(move |msg| Message::Org { id, msg })
        });
        Task::batch(arranged)
    }

    /// The organization whose conversation the user is looking at. `None` if the
    /// window doesn't have the focus, and on pages that show no messages: the
    /// login screen and the People page.
    fn watched(&self) -> Option<org::Id> {
        let is_looking = self.focus == Focus::Held && matches!(self.screen, Screen::Main);
        if !is_looking || self.home.is_people() {
            return None;
        }
        self.orgs.get(self.active()).map(|org| org.id)
    }

    /// Mark the messages in the open conversation as read if the window has the
    /// focus, and send typing notifications.
    fn read(&mut self) -> Task<Message> {
        let watched = self.watched();
        let mut tasks = Vec::new();
        for org in &mut self.orgs {
            let id = org.id;
            let read = org.read_visible(watched == Some(id));
            let typing = org.follow_typing();
            tasks.push(Task::batch([read, typing]).map(move |msg| Message::Org { id, msg }));
        }
        Task::batch(tasks)
    }

    /// Show notifications for new messages in an organization. Each is marked
    /// with whether its conversation is open in the focused window.
    fn notify(&mut self, id: org::Id, news: Vec<notification::News>) -> Task<Message> {
        let is_here = self.watched() == Some(id);
        let several = self.orgs.len() > 1;
        let Some(org) = self.orgs.iter().find(|org| org.id == id) else {
            return Task::none();
        };
        let shown = news.into_iter().map(|mut news| {
            news.post.is_in_view = is_here && org.is_open(&news.place);
            self.notification.receive(news, org, several)
        });
        Task::batch(shown).map(Message::Notification)
    }

    /// Open the conversation and message of a clicked notification. If the
    /// organization is still connecting, that happens after it has connected.
    /// Does nothing if the organization was removed.
    fn open_target(&mut self, target: notification::target::Target) -> Task<Message> {
        let position = self.orgs.iter().position(|org| target.is_of(&org.account));
        let Some(org) = position.and_then(|position| self.orgs.get(position)) else {
            return Task::none();
        };
        if org.panes.is_none() {
            self.pending = Some(target);
            return Task::none();
        }
        let id = org.id;
        let now = target
            .message
            .and_then(|id| org.unread.place_of(id).cloned());
        let place = now.or(target.place()).map(chat::Place::from);
        let went = self.go(switcher::Target {
            org: id,
            place: place.clone(),
        });
        let Some((place, message)) = place.zip(target.message) else {
            return went;
        };
        let msg = org::Message::Panes(panes::Message::GoTo { place, id: message });
        Task::batch([went, self.handle(Message::Org { id, msg })])
    }

    /// Open a menu in an organization, and close the menus of all others.
    fn open_menu(&mut self, id: org::Id, target: panes::context::Target) {
        for org in &mut self.orgs {
            if let Some(panes) = &mut org.panes {
                panes.context.close();
            }
        }
        let org = self.orgs.iter_mut().find(|org| org.id == id);
        if let Some(panes) = org.and_then(|org| org.panes.as_mut()) {
            panes.context.open(target);
        }
    }

    /// Load the avatar of a user.
    fn request_avatar(&mut self, id: org::Id, user_id: i64) -> Task<Message> {
        let org = self.orgs.iter_mut().find(|org| org.id == id);
        org.map_or_else(Task::none, |org| {
            let loading = org.handle_avatar_request(user_id);
            loading.map(move |msg| Message::Org { id, msg })
        })
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Back => self.navigate(navigation::Direction::Back),
            Message::Forward => self.navigate(navigation::Direction::Forward),
            Message::Auth(msg) => {
                let Screen::Auth(auth) = &mut self.screen else {
                    return Task::none();
                };

                let action = auth.update(msg);

                if let Some(instruction) = action.instruction {
                    match instruction {
                        auth::Instruction::Authenticated(account) => {
                            return self.sign_in(account);
                        }
                        auth::Instruction::Cancelled => {
                            self.screen = Screen::Main;
                            return Task::none();
                        }
                    }
                }

                action.task.map(Message::Auth)
            }
            Message::EventQueue { id, signal } => {
                let Some(org) = self.orgs.iter_mut().find(|org| org.id == id) else {
                    return Task::none();
                };
                let news = match &signal {
                    event_queue::Signal::Dispatch(event_queue::Event::Message(message)) => {
                        let now = panes::chat::time::now();
                        let news = notification::News::arrived(message, org.me(), now);
                        news.into_iter().collect()
                    }
                    event_queue::Signal::Connected(initial) => {
                        let last = org.newest;
                        let listed = initial.unread.iter().map(|it| {
                            let place = it.place.clone();
                            notification::News::listed(it.id, place, it.is_mention, last)
                        });
                        listed.collect()
                    }
                    event_queue::Signal::Dispatch(_) | event_queue::Signal::Disconnected => {
                        Vec::new()
                    }
                };
                let handled = org.handle_signal(signal);
                let handled = handled.map(move |msg| Message::Org { id, msg });
                let notified = self.notify(id, news);
                let pending = self.pending.take();
                let opened = pending.map_or_else(Task::none, |target| self.open_target(target));
                Task::batch([handled, notified, opened])
            }
            Message::Notification(message) => {
                let target = self.notification.update(message, &self.orgs);
                target.map_or_else(Task::none, |target| self.open_target(target))
            }
            Message::Update(msg) => self.update.update(msg).map(Message::Update),
            Message::Tray(msg) => self.tray.update(msg).map(Message::Tray),
            Message::Org { id, msg } => {
                let Some(org) = self.orgs.iter_mut().find(|org| org.id == id) else {
                    return Task::none();
                };
                let action = org.update(msg, self.now);
                let task = action.task.map(move |msg| Message::Org { id, msg });
                let Some(instruction) = action.instruction else {
                    return task;
                };
                let followed = match instruction {
                    org::Instruction::Switch => {
                        let position = self.orgs.iter().position(|org| org.id == id);
                        self.active_org = position.unwrap_or(self.active_org);
                        self.home.leave();
                        Task::none()
                    }
                    org::Instruction::Update(msg) => self.update.update(msg).map(Message::Update),
                    org::Instruction::Tray(msg) => self.tray.update(msg).map(Message::Tray),
                    org::Instruction::Appearance(change) => {
                        let task = self.appearance.change(change);
                        if self.appearance.hides_previews {
                            let all_panes = self.orgs.iter_mut();
                            let all_panes = all_panes.filter_map(|org| org.panes.as_mut());
                            all_panes.for_each(|panes| panes.gallery.cancel());
                            embeds::Cache::shared().stop();
                        }
                        task.map(Message::Appearance)
                    }
                    org::Instruction::ForgetSites => {
                        let all_panes = self.orgs.iter_mut();
                        let all_panes = all_panes.filter_map(|org| org.panes.as_mut());
                        all_panes.for_each(|panes| panes.gallery.forget_sites());
                        Task::none()
                    }
                    org::Instruction::Notification(change) => {
                        let change = notification::Message::Change(change);
                        self.notification.update(change, &self.orgs);
                        Task::none()
                    }
                    org::Instruction::SignOut => {
                        self.sign_out(id);
                        if let Screen::Auth(auth) = &self.screen {
                            // No account is left, so delete the cached previews
                            // of links in its messages.
                            let cleared = Task::future(forget_previews()).discard();
                            Task::batch([auth.focus().map(Message::Auth), cleared])
                        } else {
                            Task::none()
                        }
                    }
                };
                Task::batch([task, followed])
            }
            Message::SelectOrg(index) => {
                for panes in self.orgs.iter_mut().filter_map(|org| org.panes.as_mut()) {
                    panes.card = None;
                }
                if index < self.orgs.len() {
                    self.active_org = index;
                    self.home.leave();
                }
                Task::none()
            }
            Message::Shortcut(action) => match action {
                shortcut::Action::Switch => self.switch(),
                shortcut::Action::List => {
                    self.list();
                    Task::none()
                }
                shortcut::Action::Section(step) => self.section(step),
                // The other shortcuts don't work while a dialog covers the
                // page.
                _ if self.is_covered() => Task::none(),
                shortcut::Action::Go(step) => self.step(step, false),
                shortcut::Action::GoUnread(step) => self.step(step, true),
                shortcut::Action::Direct => self.handle(Message::Home(home::Message::Enter)),
                shortcut::Action::Organization(number) => {
                    self.handle(Message::SelectOrg(number.saturating_sub(1)))
                }
                shortcut::Action::Read => match self.place().map(|(org, _)| org.id) {
                    Some(id) => self.handle(Message::Org {
                        id,
                        msg: org::Message::Panes(panes::Message::Escape),
                    }),
                    None => Task::none(),
                },
                shortcut::Action::ReadChannels => {
                    // Home can have an active organization for its open DM,
                    // but it never shows that organization's channels.
                    let Some(org) = self.orgs.get(self.active_org) else {
                        return Task::none();
                    };
                    if self.home.is_shown()
                        || !org.is_connected
                        || org.panes.as_ref().is_none_or(Panes::panel_is_over)
                    {
                        return Task::none();
                    }
                    let read = panes::context::Request::ReadChannels;
                    let send = panes::context::Message::Send(read);
                    self.handle(Message::Org {
                        id: org.id,
                        msg: org::Message::Panes(panes::Message::Context(send)),
                    })
                }
                shortcut::Action::Search if self.home.is_people() => people::focus(),
                shortcut::Action::Search => {
                    let Some(id) = self.orgs.get(self.active()).map(|org| org.id) else {
                        return Task::none();
                    };
                    let open = panes::search::Message::Open(window::Room::Over);
                    self.handle(Message::Org {
                        id,
                        msg: org::Message::Panes(panes::Message::Search(open)),
                    })
                }
            },
            Message::CloseShortcuts => {
                self.is_listing = false;
                Task::none()
            }
            Message::Switcher(msg) => {
                let open = self.target();
                let Some(switcher) = &mut self.switcher else {
                    return Task::none();
                };
                let action = switcher.update(msg, &self.orgs, &self.visits, open.as_ref());
                let followed = match action.instruction {
                    Some(switcher::Instruction::Go(target)) => {
                        self.switcher = None;
                        self.go(target)
                    }
                    Some(switcher::Instruction::Close) => {
                        self.switcher = None;
                        Task::none()
                    }
                    Some(switcher::Instruction::RequestAvatar(id, user_id)) => {
                        self.request_avatar(id, user_id)
                    }
                    None => Task::none(),
                };
                Task::batch([action.task.map(Message::Switcher), followed])
            }
            Message::Home(msg) => {
                let action = self.home.update(msg);
                let followed = match action.instruction {
                    Some(home::Instruction::Write) => write(chat::Pane::Main),
                    Some(home::Instruction::Menu(id, target)) => {
                        self.open_menu(id, target);
                        Task::none()
                    }
                    Some(home::Instruction::RequestAvatar(id, user_id)) => {
                        self.request_avatar(id, user_id)
                    }
                    Some(home::Instruction::Find) => self.switch(),
                    None => Task::none(),
                };
                Task::batch([action.task.map(Message::Home), followed])
            }
            Message::OpenMenu(index) => {
                if let Some(id) = self.orgs.get(index).map(|org| org.id) {
                    self.open_menu(id, panes::context::Target::Organization);
                }
                Task::none()
            }
            Message::AddAccount => {
                let auth = auth::Auth::with_cancel();
                let focus = auth.focus().map(Message::Auth);
                self.screen = Screen::Auth(auth);
                focus
            }
            // Only the login screen uses this address.
            Message::UrlReceived(url) => self.handle(Message::Auth(auth::Message::Returned(url))),
            Message::Appearance(msg) => self.appearance.change(msg).map(Message::Appearance),
            Message::Menu(msg) => {
                let action = menubar::update(msg);
                // The organization can be removed between the click on a menu
                // item and its message.
                let active = self.active();
                let org = match self.screen {
                    Screen::Main => self.orgs.get_mut(active),
                    Screen::Auth(_) => None,
                };
                match (action.instruction, org) {
                    (Some(menubar::Instruction::Theme(choice)), _) => {
                        return self
                            .handle(Message::Appearance(appearance::Message::Choose(choice)));
                    }
                    (Some(menubar::Instruction::Shortcuts), _) => self.list(),
                    (Some(menubar::Instruction::Complete), _) => self.update_item.install(),
                    (Some(menubar::Instruction::CheckForUpdates), Some(org)) => {
                        org.open_about();
                        let check = update::Message::Check(update::Asker::Person);
                        return self.update.update(check).map(Message::Update);
                    }
                    (Some(menubar::Instruction::AddOrganization), _) => {
                        return self.handle(Message::AddAccount);
                    }
                    (Some(menubar::Instruction::Settings), Some(org)) => org.open_settings(),
                    (Some(menubar::Instruction::HideMuted(hides)), Some(org)) => {
                        org.hide_muted(hides)
                    }
                    (Some(menubar::Instruction::CollapseGroups), Some(org)) => {
                        org.collapse_groups()
                    }
                    (_, None) | (None, _) => {}
                }
                action.task.map(Message::Menu)
            }
            // `update` shows the window.
            Message::Present => Task::none(),
            Message::CloseError => {
                self.error = None;
                Task::none()
            }
            // Every message makes the window draw again.
            Message::HighlighterLoaded => Task::none(),
            Message::Placement(message) => {
                // From here on, a click on the icon opens a new window, even if
                // this one is still there.
                if let placement::Message::Closing(id) = message
                    && self.window == Some(id)
                {
                    self.window = None;
                    self.focus = Focus::Lost;
                }
                self.placement.update(message).map(Message::Placement)
            }
            // The user closed this window before it was there, which had no
            // effect.
            Message::Opened(id) if self.window != Some(id) => runtime::window::close(id),
            Message::Opened(_) => Task::none(),
            Message::Minimizing(is_minimizing) => {
                self.is_minimizing = is_minimizing;
                if is_minimizing {
                    self.focus = Focus::Lost;
                }
                // The user asked for the window while it was being minimized.
                let asked = self.window.filter(|_| self.focus != Focus::Lost);
                asked.map_or_else(Task::none, runtime::window::present)
            }
            Message::Closed if self.window.is_none() && !self.tray.is_shown() => runtime::exit(),
            Message::Closed => Task::none(),
            Message::Focused(is_focused) => {
                self.focus = match self.focus {
                    // A window that is closing can still get the focus.
                    _ if is_focused && self.window.is_some() => Focus::Held,
                    Focus::Held => Focus::Lost,
                    // A new window reports that it has no focus before it gets it.
                    focus => focus,
                };
                Task::none()
            }
            Message::Tick => {
                self.now = panes::chat::time::now();
                Task::none()
            }
        }
    }

    /// Draw the window.
    pub fn view(&self) -> Element<'_, Message> {
        let typography = self
            .appearance
            .typography
            .for_theme(self.appearance.theme());
        typography.with(|| match &self.screen {
            Screen::Auth(auth) => {
                let auth = auth.view().map(Message::Auth).boxed();
                window::frame(edition::NAME, None, self.with_update(self.with_error(auth)))
            }
            Screen::Main => self.main(),
        })
    }

    fn main(&self) -> Element<'_, Message> {
        let is_home = self.home.is_shown();
        let rail = || {
            let places = home::tiles(&self.home, &self.orgs);
            let places = places.into_iter().map(|it| it.map(Message::Home).boxed());
            organization::rail(
                places.collect::<Vec<_>>(),
                org::tiles(
                    &self.orgs,
                    (!is_home).then_some(self.active_org),
                    Message::SelectOrg,
                    Message::OpenMenu,
                ),
                organization::add(Message::AddAccount),
            )
        };
        let Some(org) = self.orgs.get(self.active()) else {
            let empty = notice::empty("No organizations", Some("Click + to add one."));
            return window::frame(
                edition::NAME,
                None,
                self.with_dialogs(self.with_update(self.with_error(window::plain(rail(), empty)))),
            );
        };
        let content = org.panes.as_ref().and_then(|panes| {
            let route = move |message| Message::Org {
                id: org.id,
                msg: org::Message::Panes(message),
            };
            let settings = self.settings();
            let sidebar = if is_home {
                let sidebar = home::sidebar(&self.home, &self.orgs);
                sidebar.map(Message::Home).boxed()
            } else {
                panes::sidebar(panes, org, settings.channels, self.now)
                    .map(route)
                    .boxed()
            };
            let page = if self.home.is_people() {
                let page = home::page(&self.home, &self.orgs);
                page.map(Message::Home).boxed()
            } else {
                panes::conversation(panes, org, settings).map(route).boxed()
            };
            let user_bar = panes::user_bar(panes, org, self.shared())?;
            let user_bar = self.with_question(user_bar.map(route).boxed(), org);
            Some(window::panes(
                rail(),
                sidebar,
                user_bar,
                page,
                settings.is_compact,
            ))
        });
        let connecting = || {
            let words = org.account.server_url.as_str();
            self.with_update(window::plain(
                rail(),
                notice::busy("Connecting to Zulip...", words),
            ))
        };
        let (title, icon) = if is_home {
            (home::NAME, None)
        } else if org.info.name.is_empty() {
            (edition::NAME, org.icon.as_ref())
        } else {
            (org.info.name.as_str(), org.icon.as_ref())
        };
        let content = self.with_error(content.unwrap_or_else(connecting));
        // The dialogs are added last, so that they cover everything else.
        let content = self.with_dialogs(content);
        let (back, forward) = self.navigation();
        let frame = window::navigable(title, icon, content, back, forward);
        // The dialog with the reactions shows the profile card itself, on top
        // of the dialog.
        let has_reactions = org.panes.as_ref().is_some_and(|it| it.reacted().is_some());
        let frame = self.with_card(frame, org, !has_reactions);
        self.with_menu(frame, org)
    }

    /// The settings that are the same for all organizations.
    fn shared(&self) -> settings::Shared<'_> {
        settings::Shared {
            theme: &self.appearance,
            notification: &self.notification,
            update: &self.update,
            tray: &self.tray,
        }
    }

    /// The settings that decide how messages are drawn.
    fn settings(&self) -> panes::chat::Settings<'_> {
        panes::chat::Settings {
            theme: self.appearance.theme(),
            palette: self.appearance.palette(),
            names: self.appearance.names,
            channels: self.appearance.channels,
            is_compact: self.appearance.is_compact,
            hides_timestamps: self.appearance.hides_timestamps,
            now: self.now,
            several: self.orgs.len() > 1,
            previews: !self.appearance.hides_previews,
        }
    }

    /// Show the open dialog over the window. On the Direct Messages page, it
    /// can belong to an organization other than `open`.
    fn with_question<'a>(
        &'a self,
        base: Element<'a, Message>,
        open: &'a org::Org,
    ) -> Element<'a, Message> {
        if let Some(picker) = self.home.picker() {
            let route = |message| Message::Home(home::Message::Picker(message));
            let view = move || home::picker::view(picker, &self.orgs).map(route).boxed();
            return modal::ask(base, Some(view), route(home::picker::Message::Cancel));
        }
        let others = self.orgs.iter().filter(|_| self.home.is_shown());
        let dialog = [open].into_iter().chain(others).find_map(|org| {
            let dialog = org.panes.as_ref()?.context.dialog()?;
            Some((org.id, dialog))
        });
        let Some((id, dialog)) = dialog else {
            return self.with_reactions(base, open);
        };
        let route = move |message| Message::Org {
            id,
            msg: org::Message::Panes(panes::Message::Context(panes::context::Message::Dialog(
                message,
            ))),
        };
        let view = move || dialog::view(dialog).map(route).boxed();
        modal::ask(base, Some(view), route(dialog::Message::Dismiss))
    }

    /// Show the dialog with everyone who reacted to a message, and over that
    /// the profile card of the user who was clicked in it.
    fn with_reactions<'a>(
        &'a self,
        base: Element<'a, Message>,
        org: &'a org::Org,
    ) -> Element<'a, Message> {
        let route = move |message| Message::Org {
            id: org.id,
            msg: org::Message::Panes(panes::Message::Reacted(message)),
        };
        let reacted = org.panes.as_ref().and_then(Panes::reacted);
        let view = reacted.map(|(reacted, message)| {
            move || {
                let view = reacted.view(message, org);
                self.with_card(view.map(route).boxed(), org, true)
            }
        });
        let on_close = route(panes::reacted::Message::Close);
        modal::over(modal::Size::Medium, base, view, on_close)
    }

    /// Show the quick switcher or the keyboard shortcuts over the window.
    fn with_dialogs<'a>(&'a self, content: Element<'a, Message>) -> Element<'a, Message> {
        let view = self.switcher.as_ref().map(|state| {
            move || {
                let view = switcher::view(state, &self.orgs, self.appearance.channels);
                view.map(Message::Switcher).boxed()
            }
        });
        let on_close = Message::Switcher(switcher::Message::Close);
        let content = ui::component::switcher::over(content, view, on_close);
        let sections = self.is_listing.then_some(shortcut::sections);
        shortcuts::over(content, sections, Message::CloseShortcuts)
    }

    /// Show the error about the saved accounts above `content`.
    fn with_error<'a>(&self, content: Element<'a, Message>) -> Element<'a, Message> {
        let error = self.error.map(|words| (words, Message::CloseError));
        notice::above(error, content)
    }

    /// Show the open profile card next to where the user was clicked. It is
    /// left out if `is_here` is `false`, because the reactions dialog shows it.
    fn with_card<'a>(
        &'a self,
        frame: Element<'a, Message>,
        org: &'a org::Org,
        is_here: bool,
    ) -> Element<'a, Message> {
        let route = move |message| Message::Org {
            id: org.id,
            msg: org::Message::Panes(panes::Message::Profile(message)),
        };
        let card = org.panes.as_ref().filter(|_| is_here).and_then(|panes| {
            let id = panes.card.as_ref()?.id();
            let (edges, card) = panes::profile::card(panes, org, &self.mutual(org, id), self.now)?;
            Some((edges, card.map(route).boxed()))
        });
        let (close, escape) = (
            panes::profile::Message::Close,
            panes::profile::Message::Escape,
        );
        anchor::beside(frame, card, route(close), route(escape))
    }

    /// The names of the other organizations that a user is in too. Users are
    /// matched by email address, so both organizations have to show it.
    fn mutual(&self, org: &org::Org, id: i64) -> Vec<&str> {
        let email = org.person(id).and_then(|it| it.delivery_email.as_deref());
        let Some(email) = email.filter(|_| id != org.me()) else {
            return Vec::new();
        };
        let is_them = |user: &canard_model::user::User| {
            let other = user.delivery_email.as_deref();
            user.is_active && other.is_some_and(|other| other.eq_ignore_ascii_case(email))
        };
        let others = self.orgs.iter();
        let others = others.filter(|it| it.client.base_url() != org.client.base_url());
        let others = others.filter(|it| it.users.iter().any(is_them));
        others.map(org::Org::name).collect()
    }

    /// Show the open menu over the window. It can belong to an organization
    /// other than `open`.
    fn with_menu<'a>(
        &'a self,
        frame: Element<'a, Message>,
        open: &'a org::Org,
    ) -> Element<'a, Message> {
        let has_menu = |org: &&org::Org| org.panes.as_ref().is_some_and(|it| it.context.is_open());
        let org = self.orgs.iter().find(has_menu).unwrap_or(open);
        let route = move |message| Message::Org {
            id: org.id,
            msg: org::Message::Panes(panes::Message::Context(message)),
        };
        let groups = org.panes.as_ref().and_then(|panes| {
            let groups = panes::context::groups(panes, org, self.now)?.into_iter();
            let groups = groups.map(|group| {
                let items = group.into_iter();
                items.map(|item| item.map(route)).collect()
            });
            Some(groups.collect())
        });
        context::area(frame, groups, route(panes::context::Message::Close))
    }

    /// The menu bar, on systems that have one.
    pub fn menu(&self) -> menu::Bar<Message> {
        menubar::view(menubar::Situation {
            theme: &self.appearance.choice,
            is_signed_in: matches!(self.screen, Screen::Main),
            organization: self.organization(),
        })
        .map(Message::Menu)
    }

    /// The state of the shown organization that the menu bar needs. `None` if
    /// it isn't connected.
    fn organization(&self) -> Option<menubar::Organization> {
        let is_signed_in = matches!(self.screen, Screen::Main);
        let org = self.orgs.get(self.active());
        let org = org.filter(|org| is_signed_in && org.self_user.is_some())?;
        let panes = org.panes.as_ref()?;
        Some(menubar::Organization {
            hides_muted: panes.sidebar.hides_muted,
        })
    }

    /// Show the update button in the corner of a page without the user bar,
    /// which normally contains it.
    fn with_update<'a>(&'a self, content: Element<'a, Message>) -> Element<'a, Message> {
        let mark = panes::settings::updates::mark(&self.update);
        component::update::corner(mark.map(|it| it.map(Message::Update).boxed()), content)
    }

    /// Listen to events that don't come from widgets, such as shortcuts and
    /// window events.
    pub fn subscription(&self) -> Subscription<Message> {
        let url_sub = Subscription::batch([
            event::listen_url().map(|url| Message::UrlReceived(url.into())),
            device::mode_changes().map(device_mode),
            runtime::window::focus().map(Message::Focused),
            Subscription::batch([
                runtime::window::moved().map(|()| placement::Message::Moved),
                runtime::window::closing().map(placement::Message::Closing),
            ])
            .map(Message::Placement),
            runtime::window::closed().map(|_| Message::Closed),
            menu::settings_shortcut().map(|()| Message::Menu(menubar::Message::Settings)),
            shortcut::listen().map(Message::Shortcut),
            self.update.subscription().map(Message::Update),
        ]);

        match &self.screen {
            Screen::Auth(auth) => {
                Subscription::batch([auth.subscription().map(Message::Auth), url_sub])
            }
            Screen::Main => {
                // Tick faster while a message is being sent, to show when it
                // takes long.
                let all_panes = self.orgs.iter().filter_map(|org| org.panes.as_ref());
                let is_sending = all_panes.into_iter().any(|panes| panes.chat.is_sending());
                let seconds = if is_sending { 2 } else { 60 };
                let ticks = time::every(Duration::from_secs(seconds)).map(|_| Message::Tick);
                let navigation = runtime::window::navigation().map(|direction| match direction {
                    runtime::window::Navigation::Back => Message::Back,
                    runtime::window::Navigation::Forward => Message::Forward,
                });
                Subscription::batch([ticks, url_sub, navigation])
            }
        }
    }

    /// The theme to draw with.
    pub fn theme(&self) -> Theme {
        self.appearance.theme().clone()
    }
}

fn device_mode(mode: Option<Mode>) -> Message {
    Message::Appearance(appearance::Message::Device(mode))
}

/// Focus the composer of a pane.
fn write(pane: chat::Pane) -> Task<Message> {
    composer::focus(pane.text())
}

/// Delete the cached previews of all websites.
async fn forget_previews() {
    if let Err(error) = embeds::Cache::shared().clear().await {
        tracing::warn!("The previews of websites were not deleted: {error}");
    }
}

/// Start the Zulip event queue for a specific org.
fn start_event_queue(client: &Client, id: org::Id) -> Task<Message> {
    let client = client.clone();
    Task::sip(
        event_queue::connect(client),
        move |signal| Message::EventQueue { id, signal },
        |never| match never {},
    )
}

enum Screen {
    Auth(auth::Auth),
    /// One or more orgs are loading or loaded.
    Main,
}

/// The keyboard focus of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    /// The window is closed, minimized or behind another app.
    Lost,
    /// The user asked for the window, and it doesn't have the focus yet.
    Requested,
    /// The window has the focus.
    Held,
}

#[cfg(test)]
mod tests {
    mod about;
    mod activity;
    mod alerts;
    mod capitals;
    mod channels;
    mod closing;
    mod directs;
    mod embeds;
    mod galleries;
    mod harness;
    mod integrations;
    mod mentions;
    mod menus;
    mod navigation;
    mod newcomers;
    mod notices;
    mod profiles;
    mod reactions;
    mod reconnects;
    mod replies;
    mod searches;
    mod sending;
    mod shortcuts;
    mod signing;
    mod switching;
    mod themes;
    mod threads;
    mod unreads;
    mod unrolled;
    mod updates;
    mod views;
    mod visibility;

    use super::*;
    use crate::fixture;
    use crate::panes::{forum, gallery, sidebar};
    use canard_model::emoji;
    use canard_model::folder::Folder;
    use canard_model::reaction::Reaction;
    use canard_model::stream::Stream;
    use canard_model::user::Role;
    use ui::content::text_editor;
    use ui::runtime::keyboard;
    use ui::testing;
    use ui::theme::scheme;

    const WINDOW: (f32, f32) = (1200.0, 1180.0);

    fn canard(orgs: Vec<org::Org>) -> Canard {
        testing::load_highlighter();
        Canard {
            screen: Screen::Main,
            orgs,
            active_org: 0,
            home: home::State::default(),
            switcher: None,
            is_listing: false,
            next_id: 10,
            now: fixture::NOW,
            window: Some(runtime::window::Id::unique()),
            focus: Focus::Lost,
            is_minimizing: false,
            appearance: appearance::State::load(),
            visits: visit::Visits::load(),
            history: Default::default(),
            placement: placement::State::load(),
            notification: notification::State::start().0,
            update: update::State::start().0,
            update_item: menubar::UpdateItem::new().0,
            tray: tray::State::start().0,
            pending: None,
            error: None,
            removed: Vec::new(),
        }
    }

    fn panes(message: panes::Message) -> Message {
        Message::Org {
            id: org::Id(0),
            msg: org::Message::Panes(message),
        }
    }

    fn chat(message: chat::Message) -> Message {
        panes(panes::Message::Chat(message))
    }

    /// Click what `target` finds, and handle the messages that follow.
    fn press(canard: &mut Canard, target: &'static str) {
        let mut ui = testing::view(canard.view(), WINDOW);
        ui.click(target).unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = canard.update(message);
        }
    }

    /// Click `item` in the menu below the name of the organization.
    fn choose(canard: &mut Canard, item: &'static str) {
        let mut ui = testing::view(canard.view(), WINDOW);
        ui.click(testing::symbol("chevron_down")).unwrap();
        testing::wait(&mut ui);
        ui.click(item).unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = canard.update(message);
        }
    }

    fn settings(message: settings::Message) -> Message {
        panes(panes::Message::Settings(message))
    }

    fn shows(canard: &Canard, text: &'static str) -> bool {
        testing::view(canard.view(), WINDOW).find(text).is_ok()
    }

    /// Start the app again with the saved files.
    fn restart() -> Canard {
        Canard::new(appearance::load(), &Instance::start().unwrap()).0
    }

    /// Save an organization and its account, as if the app had run before.
    fn saved(org: &mut org::Org) {
        org.persist();
        session::add(org.account.clone()).unwrap();
    }

    fn place(canard: &Canard) -> Option<(i64, Option<String>)> {
        let place = canard.orgs[canard.active_org].panes.as_ref()?.place()?;
        Some((place.stream_id()?, place.name().map(ToString::to_string)))
    }

    /// The message for a connection of `org` to its server.
    fn connected(org: &org::Org, streams: Vec<Stream>) -> Message {
        let initial = event_queue::Initial {
            subscriptions: streams,
            realm_users: org.users.clone(),
            realm_name: org.info.name.clone(),
            self_user_id: 1,
            ..event_queue::Initial::default()
        };
        Message::EventQueue {
            id: org.id,
            signal: event_queue::Signal::Connected(initial),
        }
    }

    fn person(email: &str) -> session::Account {
        session::Account {
            email: email.into(),
            ..fixture::account()
        }
    }

    fn emails() -> Vec<String> {
        let accounts = session::load().into_iter();
        accounts.map(|account| account.email).collect()
    }

    /// An app with two accounts, signed in one after another.
    fn two() -> Canard {
        let mut canard = canard(Vec::new());
        for email in ["ada@harbor.example", "imke@harbor.example"] {
            let _ = canard.sign_in(person(email));
        }
        canard
    }

    #[test]
    fn accounts_file_that_is_damaged_meanwhile_does_not_lose_the_others() {
        let mut canard = two();
        std::fs::write(session::path(), "[{").unwrap();
        let _ = canard.sign_in(person("teo@harbor.example"));
        let all = [
            "ada@harbor.example",
            "imke@harbor.example",
            "teo@harbor.example",
        ];
        assert_eq!(emails(), all);
        assert!(shows(
            &canard,
            "Your accounts file was damaged and has been replaced."
        ));

        std::fs::write(session::path(), "[{").unwrap();
        let id = canard.orgs[0].id;
        canard.sign_out(id);
        assert_eq!(emails(), all[1..]);
    }

    #[test]
    fn accounts_that_can_not_be_saved_or_removed_show_an_error() {
        const UNSAVED: &str = "Couldn't save your account. You'll have to sign in again next time.";

        let mut canard = canard(Vec::new());
        // A folder at the path of the accounts file, so that saving fails.
        let folder = session::path().join("inside");
        std::fs::create_dir_all(&folder).unwrap();
        let _ = canard.sign_in(person("ada@harbor.example"));
        assert!(shows(&canard, UNSAVED));
        press(&mut canard, testing::symbol("x"));
        assert!(!shows(&canard, UNSAVED));

        let id = canard.orgs[0].id;
        canard.sign_out(id);
        assert!(shows(
            &canard,
            "Couldn't remove your account from this computer."
        ));

        // The next time that saving works, both accounts are saved.
        let _ = canard.sign_in(person("ada@harbor.example"));
        std::fs::remove_dir(&folder).unwrap();
        std::fs::remove_dir(session::path()).unwrap();
        let _ = canard.sign_in(person("imke@harbor.example"));
        assert_eq!(emails(), ["ada@harbor.example", "imke@harbor.example"]);
        assert!(!shows(&canard, UNSAVED));
    }

    #[test]
    fn an_account_that_could_not_be_removed_goes_with_the_next_change() {
        let mut canard = two();
        let file = std::fs::read(session::path()).unwrap();
        // A folder at the path of the accounts file, so that saving fails.
        std::fs::remove_file(session::path()).unwrap();
        std::fs::create_dir_all(session::path().join("inside")).unwrap();
        let id = canard.orgs[0].id;
        canard.sign_out(id);
        assert!(shows(
            &canard,
            "Couldn't remove your account from this computer."
        ));
        std::fs::remove_dir(session::path().join("inside")).unwrap();
        std::fs::remove_dir(session::path()).unwrap();
        std::fs::write(session::path(), file).unwrap();
        let _ = canard.sign_in(person("teo@harbor.example"));
        assert_eq!(emails(), ["imke@harbor.example", "teo@harbor.example"]);
        // The removed account is saved again when it signs in again.
        let _ = canard.sign_in(person("ada@harbor.example"));
        assert_eq!(emails().len(), 3);
    }

    #[test]
    fn signing_out_deletes_all_files_of_the_organization() {
        let mut org = fixture::org();
        saved(&mut org);
        let account = org.account.clone();
        let mut canard = canard(vec![org]);
        assert!(cache::load(&account).is_some());
        canard.sign_out(org::Id(0));
        assert!(cache::load(&account).is_none());
    }

    #[test]
    fn damaged_accounts_are_reported_at_the_start() {
        let mut canard = two();
        assert!(!shows(
            &canard,
            "Your saved accounts were damaged. Sign in again."
        ));
        std::fs::write(session::path(), "[{").unwrap();
        canard = restart();
        assert!(shows(
            &canard,
            "Your saved accounts were damaged. Sign in again."
        ));
        std::fs::create_dir_all(session::path().join("inside")).unwrap();
        canard = restart();
        assert!(shows(&canard, "Couldn't read your saved accounts."));
    }

    #[test]
    fn the_first_start_opens_the_first_channel() {
        let mut org = fixture::org();
        org.streams[2].is_pinned = true;
        saved(&mut org);
        assert_eq!(place(&restart()), Some((3, None)));
        // A muted channel is not opened if the sidebar hides muted channels.
        org.streams[2].is_muted = true;
        org.hide_muted(true);
        assert_eq!(place(&restart()), Some((1, None)));
    }

    #[test]
    fn a_restart_opens_the_same_place_in_the_same_organization() {
        saved(&mut fixture::org());
        let mut other = fixture::account();
        other.email = "imke@harbor.example".into();
        let mut second = org::Org::new(org::Id(1), other);
        let first = fixture::org();
        second.self_user = first.self_user;
        second.streams = first.streams;
        second.panes = first.panes;
        saved(&mut second);

        let mut canard = restart();
        assert_eq!(canard.active_org, 0);
        let post = sidebar::Message::SelectTopic {
            stream_id: fixture::FORUM,
            topic: "boats".into(),
        };
        let _ = canard.update(panes(panes::Message::Sidebar(post)));
        let _ = canard.update(Message::SelectOrg(1));
        let mut canard = restart();
        assert_eq!(canard.active_org, 1);
        let _ = canard.update(Message::SelectOrg(0));
        assert_eq!(
            place(&canard),
            Some((fixture::FORUM, Some("boats".to_owned())))
        );
        // The channel stays open after the server has sent the same channels.
        let connected = connected(&canard.orgs[0], fixture::org().streams);
        let _ = canard.update(connected);
        assert_eq!(place(&canard).unwrap().0, fixture::FORUM);
        // The post was deleted, so it is missing in the list of topics.
        let topics = sidebar::Message::TopicsLoaded {
            stream_id: fixture::FORUM,
            topics: Ok(Vec::new()),
        };
        let _ = canard.update(panes(panes::Message::Sidebar(topics)));
        assert_eq!(place(&canard), Some((fixture::FORUM, None)));
    }

    #[test]
    fn the_first_channel_opens_if_the_last_one_is_gone() {
        let mut org = fixture::org();
        saved(&mut org);
        let select = |id| panes(panes::Message::Sidebar(sidebar::Message::Select(id)));
        let _ = restart().update(select(3));
        // The channel was archived, and the cache already knows that.
        org.streams[2].is_archived = true;
        org.persist();
        assert_eq!(place(&restart()), Some((1, None)));
        let _ = restart().update(select(3));

        // The channel is missing in the list from the server, but not yet in
        // the cache.
        org.streams[2].is_archived = false;
        org.persist();
        let mut canard = restart();
        assert_eq!(place(&canard), Some((3, None)));
        let mut left = org.streams.clone();
        left.remove(2);
        let connected_without = connected(&canard.orgs[0], left.clone());
        let _ = canard.update(connected_without);
        assert_eq!(place(&canard), Some((5, None)));

        // If no channel is left, nothing is open.
        let mut canard = restart();
        let none = connected(&canard.orgs[0], Vec::new());
        let _ = canard.update(none);
        assert_eq!(place(&canard), None);
        assert!(shows(&canard, "No channel selected"));
    }

    #[test]
    fn someone_who_opened_a_channel_stays_there_when_the_server_answers() {
        let mut org = fixture::org();
        saved(&mut org);
        let mut canard = restart();
        let select = |id| panes(panes::Message::Sidebar(sidebar::Message::Select(id)));
        let _ = canard.update(select(4));
        let words = text_editor::Edit::Paste(std::sync::Arc::new("half a word".to_owned()));
        let typed = chat::composer::Message::Typed(text_editor::Action::Edit(words));
        let typed = chat::Message::Composer(typed);
        let _ = canard.update(chat(typed));
        let connected = connected(&canard.orgs[0], org.streams.clone());
        let _ = canard.update(connected);
        assert_eq!(place(&canard), Some((4, None)));
        assert!(
            canard.orgs[0]
                .panes
                .as_ref()
                .unwrap()
                .chat
                .is_writing(&chat::Place::channel(4))
        );
    }

    #[test]
    fn a_first_sign_in_opens_the_first_channel_once_it_is_known() {
        let mut canard = canard(vec![org::Org::new(org::Id(0), fixture::account())]);
        assert_eq!(place(&canard), None);
        let mut known = connected(&fixture::org(), fixture::org().streams);
        if let Message::EventQueue { id, .. } = &mut known {
            *id = org::Id(0);
        }
        let _ = canard.update(known);
        assert!(place(&canard).is_some());
    }

    #[test]
    fn the_settings_open_at_the_last_section() {
        saved(&mut fixture::org());
        let mut canard = restart();
        press(&mut canard, testing::symbol("settings"));
        assert!(shows(&canard, "Organization"));
        for (page, setting) in [
            ("Theme", "Dark Themes"),
            ("Fonts", "Interface Font"),
            ("App", "Use Software Rendering"),
        ] {
            press(&mut canard, page);
            let _ = canard.update(settings(settings::Message::Close));
            let _ = canard.update(Message::Menu(menubar::Message::Settings));
            assert!(shows(&canard, setting), "{page} via the menu");
            canard = restart();
            press(&mut canard, testing::symbol("settings"));
            assert!(shows(&canard, setting), "{page} after restarting");
        }
    }

    #[test]
    fn the_gear_opens_the_settings_and_escape_closes_them() {
        let mut canard = canard(vec![fixture::org()]);
        assert!(!shows(&canard, "Sign Out"));
        press(&mut canard, testing::symbol("settings"));
        assert!(shows(&canard, "Sign Out"));
        assert!(shows(&canard, "https://harbor.example"));
        let mut ui = testing::view(canard.view(), WINDOW);
        let _ = ui.tap_key(keyboard::key::Named::Escape);
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = canard.update(message);
        }
        assert!(!shows(&canard, "Sign Out"));
    }

    #[test]
    fn the_members_stay_hidden_after_a_restart() {
        let org = fixture::org();
        let account = org.account.clone();
        let mut canard = canard(vec![org]);
        assert!(shows(&canard, "Noor Haddad"));
        press(&mut canard, testing::symbol("users"));
        assert!(!shows(&canard, "Noor Haddad"));
        let _ = canard.update(panes(panes::Message::Sidebar(sidebar::Message::Select(3))));
        assert!(!shows(&canard, "Noor Haddad"), "it is so in every channel");
        let restarted = org::Org::new(org::Id(0), account);
        assert!(restarted.panes.unwrap().members.is_hidden);
        press(&mut canard, testing::symbol("users"));
        assert!(shows(&canard, "Noor Haddad"));
    }

    #[test]
    fn the_members_open_on_top_where_there_is_no_room_beside() {
        const NARROW: (f32, f32) = (720.0, 700.0);

        let mut canard = canard(vec![fixture::org()]);
        let lists = |canard: &Canard| {
            let mut ui = testing::view(canard.view(), NARROW);
            ui.find("Noor Haddad").is_ok()
        };
        assert!(!lists(&canard));
        let mut ui = testing::view(canard.view(), NARROW);
        ui.click(testing::symbol("users")).unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = canard.update(message);
        }
        assert!(lists(&canard));
        // In a narrow window, opening another channel hides the members list.
        let _ = canard.update(panes(panes::Message::Sidebar(sidebar::Message::Select(3))));
        assert!(!lists(&canard));
        assert!(shows(&canard, "Noor Haddad"));
    }

    #[test]
    fn a_post_opens_beside_the_list_and_is_there_after_a_restart() {
        const TITLE: &str = "Spare propeller";

        let mut org = fixture::org();
        saved(&mut org);
        let mut canard = canard(vec![org]);
        let _ = canard.update(panes(panes::Message::Sidebar(sidebar::Message::Select(2))));
        assert!(shows(&canard, "Noor Haddad"));
        press(&mut canard, TITLE);
        assert!(shows(&canard, "Search or create a post..."));
        assert!(!shows(&canard, "Noor Haddad"));
        let spot = |canard: &Canard| canard.orgs[0].panes.as_ref().unwrap().spot().unwrap();
        let there = chat::Spot {
            place: chat::Place::topic(2, TITLE),
            pane: chat::Pane::Beside,
        };
        assert_eq!(spot(&canard), there);

        // The menu opens the topic in the main pane, and from there it can move
        // back next to the list.
        let mut ui = testing::view(canard.view(), WINDOW);
        ui.click(testing::symbol("ellipsis")).unwrap();
        testing::wait(&mut ui);
        ui.click("Open in Full View").unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = canard.update(message);
        }
        assert!(!shows(&canard, "Search or create a post..."));
        press(&mut canard, testing::symbol("arrow_left"));
        press(&mut canard, TITLE);
        assert_eq!(spot(&canard), there);
        let restarted = restart();
        let visited = restarted.orgs[0].visited.clone();
        assert_eq!(visited, Some(there));

        press(&mut canard, testing::symbol("x"));
        assert!(shows(&canard, "Noor Haddad"));
    }

    #[test]
    fn a_topic_beside_its_channel_has_a_row_below_it_that_opens_it_in_full() {
        let mut org = fixture::org();
        // Collapsed groups still show the open channel with its topic.
        org.streams[1].is_pinned = true;
        org.panes
            .as_mut()
            .unwrap()
            .sidebar
            .collapsed
            .toggle(sidebar::group::Key::Pinned);
        saved(&mut org);
        let mut canard = canard(vec![org]);
        // Draw only the sidebar, so that the texts in the cards and the header
        // don't count.
        let listed = |canard: &Canard| {
            let org = &canard.orgs[0];
            let (panes, plain) = (org.panes.as_ref().unwrap(), panes::channel::Style::Plain);
            let rows = panes::sidebar(panes, org, plain, fixture::NOW);
            testing::words(&mut testing::view(rows, (264.0, 1000.0)))
        };
        let count =
            |canard: &Canard, name: &str| listed(canard).iter().filter(|row| *row == name).count();
        let _ = canard.update(panes(panes::Message::Sidebar(sidebar::Message::Select(2))));
        let before = listed(&canard);
        let (joined, other, third) = (
            fixture::posts()[1].0.name.to_string(),
            "Spare propeller",
            "Oars",
        );
        let open = |topic: &str| panes(panes::Message::Forum(forum::Message::Open(topic.into())));

        // A topic that is already in the sidebar isn't listed twice.
        let _ = canard.update(open(&joined));
        assert_eq!(listed(&canard), before);
        let _ = canard.update(open(third));
        assert_eq!(count(&canard, third), 1);
        let _ = canard.update(open(other));
        assert_eq!((count(&canard, third), count(&canard, other)), (0, 1));
        let restarted = restart();
        assert_eq!(count(&restarted, other), 1);

        // The topic is renamed while it is open.
        let event = event_queue::Event::UpdateMessage {
            message_id: 70,
            message_ids: vec![70],
            content: None,
            stream_id: Some(fixture::FORUM),
            new_stream_id: None,
            old_topic: Some(other.into()),
            topic: Some("Two propellers".into()),
            rendered_content: None,
            is_whole_topic: true,
        };
        let signal = event_queue::Signal::Dispatch(event);
        let id = canard.orgs[0].id;
        let _ = canard.update(Message::EventQueue { id, signal });
        assert_eq!(count(&canard, other), 0);
        assert_eq!(count(&canard, "Two propellers"), 1);

        // A click on the row opens the topic in the main pane, and closing it
        // removes the row.
        let select = sidebar::Message::SelectTopic {
            stream_id: fixture::FORUM,
            topic: "Two propellers".into(),
        };
        let _ = canard.update(panes(panes::Message::Sidebar(select)));
        let spot = canard.orgs[0].panes.as_ref().unwrap().spot().unwrap();
        assert_eq!(spot.pane, chat::Pane::Main);
        let _ = canard.update(panes(panes::Message::Header(panes::header::Message::Leave)));
        assert_eq!(listed(&canard), before);
    }

    #[test]
    fn a_topic_covers_its_channel_where_there_is_no_room_for_both() {
        const NARROW: (f32, f32) = (900.0, 700.0);

        let mut canard = canard(vec![fixture::org()]);
        let open = chat::Message::SelectTopic("night shift".into());
        let _ = canard.update(chat(open));
        let mut ui = testing::view(canard.view(), NARROW);
        assert!(ui.find("This is the start of this topic.").is_err());
        ui.click("announcements").unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = canard.update(message);
        }
        assert_eq!(place(&canard), Some((fixture::OPEN, None)));
    }

    #[test]
    fn a_channel_stays_where_it_was_scrolled_while_a_topic_opens_and_closes() {
        const WORDS: &str = "line 20";

        let mut org = fixture::org();
        let known = &mut org.panes.as_mut().unwrap().chat;
        for id in 0..60 {
            known.insert_message(canard_model::message::Message {
                stream_id: Some(fixture::OPEN),
                ..fixture::message(100 + id, 2, "", fixture::NOW, &format!("line {id}"))
            });
        }
        let mut canard = canard(vec![org]);
        let _ = canard.update(panes(panes::Message::Header(
            panes::header::Message::ToggleMembers(window::Room::Beside),
        )));
        let mut frames = testing::Frames::new((1300.0, 700.0));
        assert_eq!(frames.show(canard.view(), 28.0, WORDS), None);
        let mut place = |canard: &Canard| {
            let place = frames.show(canard.view(), 0.0, WORDS);
            place.expect("the words are in sight").round()
        };
        let before = place(&canard);
        let open = chat::Message::SelectTopic("timetable".into());
        let _ = canard.update(chat(open));
        assert_eq!(place(&canard), before);
        let _ = canard.update(panes(panes::Message::Header(
            panes::header::Message::LeaveBeside,
        )));
        assert_eq!(place(&canard), before);
    }

    #[test]
    fn the_menu_hides_muted_channels_for_good() {
        let mut org = fixture::org();
        org.streams[2].is_muted = true;
        let account = org.account.clone();
        let mut canard = canard(vec![org]);
        assert!(shows(&canard, "general"));
        choose(&mut canard, "Hide Muted Channels");
        assert!(!shows(&canard, "general"));
        let restarted = org::Org::new(org::Id(0), account);
        assert!(restarted.panes.unwrap().sidebar.hides_muted);
        choose(&mut canard, "Hide Muted Channels");
        assert!(shows(&canard, "general"));
    }

    #[test]
    fn the_menu_collapses_every_group_that_has_a_heading() {
        let mut org = fixture::org();
        org.streams[2].is_pinned = true;
        let mut canard = canard(vec![org]);
        assert!(shows(&canard, "general"));
        choose(&mut canard, "Collapse All Groups");
        assert!(!shows(&canard, "general"));
        assert!(!shows(&canard, "night crew"));
        // The open channel is still shown.
        assert!(shows(&canard, "announcements"));

        // Without channel groups, there is no title to expand them with, so
        // nothing is collapsed.
        let mut plain = self::canard(vec![fixture::org()]);
        choose(&mut plain, "Collapse All Groups");
        assert!(shows(&plain, "night crew"));
    }

    #[test]
    fn the_menu_opens_the_settings() {
        let mut canard = canard(vec![fixture::org()]);
        choose(&mut canard, "Settings");
        assert!(shows(&canard, "Search settings"));
    }

    #[test]
    fn signing_out_asks_first_and_then_leaves_at_once() {
        let mut other = fixture::org();
        other.id = org::Id(1);
        other.account.email = "imke@harbor.example".into();
        other.info.name = "Quarry".into();
        let accounts = [fixture::account(), other.account.clone()];
        session::save(&accounts).unwrap();
        let mut canard = canard(vec![fixture::org(), other]);
        choose(&mut canard, "Sign Out");
        press(&mut canard, "Cancel");
        assert_eq!(canard.orgs.len(), 2);

        choose(&mut canard, "Sign Out");
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::click_last(&mut ui, "Sign Out");
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = canard.update(message);
        }
        assert_eq!(canard.orgs.len(), 1);
        assert_eq!(canard.orgs[canard.active_org].info.name, "Quarry");
        let left = session::load();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].email, "imke@harbor.example");

        // A message for the removed organization has no effect.
        let _ = canard.update(panes(panes::Message::Settings(settings::Message::Open)));
        assert!(!shows(&canard, "Search settings"));
    }

    #[test]
    fn the_menu_bar_opens_the_settings_and_changes_the_theme() {
        let menu = |canard: &mut Canard, msg| {
            let _ = canard.update(Message::Menu(msg));
        };
        let mut canard = canard(vec![fixture::org()]);
        menu(&mut canard, menubar::Message::Settings);
        assert!(shows(&canard, "General") && shows(&canard, "Appearance"));
        assert!(shows(&canard, "Organization"));
        menu(
            &mut canard,
            menubar::Message::Theme(appearance::Choice::Fixed(appearance::Pick::BuiltIn(
                "ash".into(),
            ))),
        );
        assert_eq!(canard.theme().design().name, "ash");
        menu(&mut canard, menubar::Message::HideMuted(true));
        assert!(canard.orgs[0].panes.as_ref().unwrap().sidebar.hides_muted);
        menu(&mut canard, menubar::Message::AddOrganization);
        assert!(matches!(canard.screen, Screen::Auth(_)));
        // On the login screen, the settings can't be opened.
        menu(&mut canard, menubar::Message::Settings);
        assert!(matches!(canard.screen, Screen::Auth(_)));
    }

    #[test]
    fn a_bad_response_from_the_browser_shows_an_error() {
        let mut canard = canard(Vec::new());
        canard.screen = Screen::Auth(auth::Auth::waiting());
        let _ = canard.update(Message::UrlReceived("zulip://login?email=a".into()));
        let mut ui = testing::view(canard.view(), WINDOW);
        let words = testing::words(&mut ui);
        assert!(words.iter().any(|it| it == "Sign-in failed. Try again."));
        assert!(
            words
                .iter()
                .any(|it| it.starts_with("Sign in with GitHub in your browser"))
        );
    }

    #[test]
    fn signing_out_of_the_last_organization_asks_to_sign_in() {
        let mut canard = canard(vec![fixture::org()]);
        let _ = canard.update(settings(settings::Message::SignOut));
        assert!(shows(&canard, "Sign in to Zulip"));
        assert!(!shows(&canard, "Cancel"));
    }

    #[test]
    fn signing_out_before_the_open_organization_keeps_it_open() {
        let mut other = fixture::org();
        other.id = org::Id(1);
        let mut canard = canard(vec![fixture::org(), other]);
        canard.active_org = 1;
        canard.sign_out(org::Id(0));
        assert_eq!(canard.orgs[canard.active_org].id, org::Id(1));
    }

    #[test]
    fn signing_in_again_takes_the_place_of_the_old_connection() {
        let mut other = fixture::org();
        other.id = org::Id(1);
        other.account.email = "imke@harbor.example".into();
        let mut canard = canard(vec![fixture::org(), other]);
        canard.active_org = 1;
        canard.screen = Screen::Auth(auth::Auth::with_cancel());
        let mut account = fixture::account();
        account.api_key = "new".into();
        let _ = canard.sign_in(account);
        assert_eq!(canard.orgs.len(), 2);
        assert_eq!(canard.active_org, 0);
        assert_eq!(canard.orgs[0].account.api_key.reveal(), "new");
        // The other account is saved too.
        let saved = session::load();
        let keys = saved.iter().map(|it| it.api_key.reveal());
        assert_eq!(keys.collect::<Vec<_>>(), ["new", "none"]);
    }

    #[test]
    fn signing_in_again_keeps_what_is_written_and_on_its_way() {
        let mut canard = canard(vec![fixture::org()]);
        let place = || chat::Place::topic(fixture::OPEN, "");
        let typed = |words: &str| {
            let paste = text_editor::Edit::Paste(std::sync::Arc::new(words.to_owned()));
            let paste = text_editor::Action::Edit(paste);
            chat(chat::Message::Composer(chat::composer::Message::Typed(
                paste,
            )))
        };
        let _ = canard.update(typed("This one fails."));
        let submit = chat::composer::Message::Submit(place());
        let _ = canard.update(chat(chat::Message::Composer(submit)));
        let _ = canard.update(typed("This one is not sent yet."));
        let pasted = chat::composer::Message::ImagePasted {
            place: place(),
            image: testing::bitmap(),
        };
        let _ = canard.update(chat(chat::Message::Composer(pasted)));

        let _ = canard.sign_in(session::Account {
            api_key: "new".into(),
            ..fixture::account()
        });
        assert_eq!(canard.orgs[0].id, org::Id(0), "answers still find it");
        let panes = canard.orgs[0].panes.as_ref().unwrap();
        let draft = panes.chat.composer.draft(&place());
        assert_eq!(draft.text.text().trim(), "This one is not sent yet.");
        assert_eq!(draft.attachments.len(), 1);
        let request = panes.chat.outgoing(0).unwrap().request.clone();
        assert_eq!(request.content, "This one fails.");
        let failed = panes::delivery::Failure {
            request,
            error: fixture::lost(),
        };
        let _ = canard.update(chat(chat::Message::Sent {
            id: 0,
            result: Err(Box::new(failed)),
        }));
        assert!(shows(&canard, "Retry") && shows(&canard, "This one fails."));
    }

    /// How many times "Paste" in the menu bar asks for an image, after a click
    /// at this position.
    fn pictures_pasted_at(canard: &Canard, x: f32, y: f32) -> usize {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::wait(&mut ui);
        testing::click(&mut ui, x, y);
        ui.drain().for_each(drop);
        let _ = ui.typewrite("a");
        assert!(ui.drain().count() > 0, "there is a field at {x}, {y}");
        testing::paste(&mut ui);
        let asks = |message: &Message| format!("{message:?}").contains("PasteImage");
        ui.into_messages().filter(asks).count()
    }

    #[test]
    fn one_who_gains_the_right_to_post_can_write_without_a_restart() {
        let mut org = fixture::org();
        org.streams[0].is_closed = true;
        let mut canard = canard(vec![org]);
        let reason = "You do not have permission to send messages in this channel.";
        assert!(shows(&canard, reason));
        let id = canard.orgs[0].id;
        let stream_id = canard.orgs[0].streams[0].id;
        let change = event_queue::channel::Change::Closed(false);
        let change = event_queue::Event::Channel { stream_id, change };
        let signal = event_queue::Signal::Dispatch(change);
        let _ = canard.update(Message::EventQueue { id, signal });
        assert!(!shows(&canard, reason));
        assert_eq!(pictures_pasted_at(&canard, 640.0, 1144.0), 1);
    }

    #[test]
    fn a_picture_is_pasted_in_the_composer_and_in_no_other_field() {
        let mut canard = canard(vec![fixture::org()]);
        assert_eq!(pictures_pasted_at(&canard, 640.0, 1144.0), 1);
        let _ = canard.update(settings(settings::Message::Open));
        assert_eq!(pictures_pasted_at(&canard, 176.0, 270.0), 0);
        canard.screen = Screen::Auth(auth::Auth::with_cancel());
        // The form is centered in the area below the title bar.
        assert_eq!(
            pictures_pasted_at(&canard, 600.0, testing::TITLE_BAR / 2.0 + 514.0),
            0
        );
    }

    #[test]
    fn sections_and_rows_of_the_settings_are_searched() {
        let mut canard = canard(vec![fixture::org()]);
        let _ = canard.update(settings(settings::Message::Open));
        assert!(!shows(&canard, "Dark Themes"));
        press(&mut canard, "Theme");
        assert!(shows(&canard, "Dark Themes"));
        let search = |text: &str| settings(settings::Message::Search(text.into()));
        let _ = canard.update(search("gradient"));
        assert!(shows(&canard, "Apply Gradient"));
        assert!(!shows(&canard, "Dark Themes"));
        assert!(!shows(&canard, "Same as Device"));
        assert!(!shows(&canard, "Account"));
        for keyword in ["compact", "IRC", "avatars"] {
            let _ = canard.update(search(keyword));
            assert!(shows(&canard, "Compact Chat"));
            assert!(!shows(&canard, "Colorful Names"));
        }
        // The search opens the only section with a match.
        let _ = canard.update(search("reveal"));
        assert!(!shows(&canard, "Dark Themes"));
        let _ = canard.update(search("EMAIL"));
        assert!(shows(&canard, "Email"));
        assert!(!shows(&canard, "Organization"));
        let _ = canard.update(search("previews"));
        assert!(shows(&canard, "Link Previews"));
        assert!(shows(&canard, "Show Website Previews"));
        assert!(!shows(&canard, "About"));
        let _ = canard.update(search("cache"));
        assert!(shows(&canard, "Clear Cache"));
        assert!(!shows(&canard, "Show Website Previews"));
        let _ = canard.update(search("about"));
        assert!(shows(&canard, "Written by Andy Terra"));
        assert!(!shows(&canard, "Show Website Previews"));
        let _ = canard.update(search("zebra"));
        assert!(shows(&canard, "No results found."));
    }

    #[test]
    fn searching_by_group_shows_whole_pages_without_unrelated_headings() {
        let mut canard = canard(vec![fixture::org()]);
        let _ = canard.update(settings(settings::Message::Open));
        let search = |text: &str| settings(settings::Message::Search(text.into()));
        let _ = canard.update(search("  APPEARANCE "));
        assert!(!shows(&canard, "General") && !shows(&canard, "About"));
        assert!(shows(&canard, "Appearance") && shows(&canard, "Theme"));
        assert!(shows(&canard, "Same as Device") && shows(&canard, "Dark Themes"));
        assert!(!shows(&canard, "Interface Font"));
        press(&mut canard, "Fonts");
        assert!(shows(&canard, "Interface Font") && shows(&canard, "Code Font"));
        assert!(shows(&canard, "Advanced") && !shows(&canard, "Font size"));
        assert!(shows(&canard, "pond-watch"));
        assert!(!shows(&canard, "Dark Themes"));
        press(&mut canard, "Advanced");
        assert!(shows(&canard, "Font size"));
        let _ = canard.update(search("Fonts"));
        assert!(shows(&canard, "Interface Font") && shows(&canard, "Font size"));
        assert!(shows(&canard, "Messages") && !shows(&canard, "Message Font Size"));

        let _ = canard.update(search("general"));
        assert!(!shows(&canard, "Appearance") && !shows(&canard, "About"));
        for name in [
            "General",
            "Account",
            "App",
            "Notifications",
            "Link Previews",
            "Organization",
        ] {
            assert!(shows(&canard, name), "{name}");
        }
        press(&mut canard, "App");
        for name in [
            "Compact Chat",
            "Show Timestamps",
            "Colorful Names",
            "Use Software Rendering",
        ] {
            assert!(shows(&canard, name), "{name}");
        }
        assert!(!shows(&canard, "Fonts") && !shows(&canard, "Theme"));
    }

    #[test]
    fn a_search_opens_the_section_with_that_name() {
        let mut canard = canard(vec![fixture::org()]);
        let _ = canard.update(settings(settings::Message::Open));
        press(&mut canard, "Notifications");
        let search = |text: &str| settings(settings::Message::Search(text.into()));
        let _ = canard.update(search("App"));
        assert!(shows(&canard, "Compact Chat") && shows(&canard, "Use Software Rendering"));
        assert!(!shows(&canard, "Fonts"));
        let _ = canard.update(search("preview"));
        assert!(shows(&canard, "Show Website Previews"));
        assert!(!shows(&canard, "Show Message Text"));
        // The other match opens when the user picks it.
        press(&mut canard, "Notifications");
        assert!(shows(&canard, "Show Message Text"));
        // Without a search, the section that the user picked is open again.
        let _ = canard.update(search("link"));
        assert!(shows(&canard, "Show Website Previews"));
        let _ = canard.update(search(""));
        assert!(shows(&canard, "Show Message Text"));
    }

    #[test]
    fn the_email_is_masked_until_it_is_asked_for() {
        const EMAIL: &str = "1@harbor.example";
        let mut canard = canard(vec![fixture::org()]);
        let _ = canard.update(settings(settings::Message::Open));
        assert!(!shows(&canard, EMAIL));
        press(&mut canard, "Reveal");
        assert!(shows(&canard, EMAIL));
        press(&mut canard, "Hide");
        assert!(!shows(&canard, EMAIL));
        press(&mut canard, "Reveal");
        let _ = canard.update(settings(settings::Message::Close));
        let _ = canard.update(settings(settings::Message::Open));
        assert!(!shows(&canard, EMAIL));
    }

    #[test]
    fn a_thread_of_the_sidebar_opens_in_place_of_the_chat_which_its_name_brings_back() {
        let mut canard = canard(vec![fixture::org()]);
        let select = sidebar::Message::SelectTopic {
            stream_id: fixture::OPEN,
            topic: "timetable".into(),
        };
        let _ = canard.update(panes(panes::Message::Sidebar(select)));
        assert!(shows(&canard, "Where does the winter table hang?"));
        assert!(!shows(&canard, "The north light is out again."));
        // The first match is in the sidebar, and the second one in the header.
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::click_last(&mut ui, "announcements");
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = canard.update(message);
        }
        assert!(shows(&canard, "The north light is out again."));
        assert_eq!(place(&canard), Some((fixture::OPEN, None)));
    }

    #[test]
    fn a_forum_opens_to_its_posts_and_a_channel_to_its_messages() {
        let mut canard = canard(vec![fixture::org()]);
        assert!(shows(&canard, "The north light is out again."));
        assert!(!shows(&canard, "New Post"));
        press(&mut canard, "boat repair");
        assert!(shows(&canard, "New Post"));
        assert!(shows(&canard, "The Heron takes on water"));
        assert!(shows(
            &canard,
            "Two buckets an hour, only when the engine runs. See the photo."
        ));
        assert!(shows(&canard, "19m ago"));
        assert!(shows(&canard, "Older posts"));
        // A forum without an open post has no composer.
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::click(&mut ui, 700.0, 1150.0);
        let _ = ui.typewrite("a");
        assert!(!ui.into_messages().any(|message| matches!(
            message,
            Message::Org {
                msg: org::Message::Panes(panes::Message::Chat(chat::Message::Composer(
                    chat::composer::Message::Typed(_)
                ))),
                ..
            }
        )));
    }

    #[test]
    fn a_channel_that_allows_no_chat_opens_to_its_posts_whatever_its_mark() {
        for change in [
            |stream: &mut Stream| stream.is_announcements = true,
            |stream: &mut Stream| stream.invite_only = true,
        ] {
            let mut org = fixture::org();
            change(&mut org.streams[1]);
            let mut canard = canard(vec![org]);
            press(&mut canard, "boat repair");
            assert!(shows(&canard, "New Post"));
        }
    }

    #[test]
    fn a_collapsed_group_stays_that_way_after_a_restart() {
        let mut org = fixture::org();
        org.streams[0].is_pinned = true;
        let account = org.account.clone();
        let mut canard = canard(vec![org]);
        press(&mut canard, "Pinned");
        let org = org::Org::new(org::Id(0), account);
        let collapsed = &org.panes.as_ref().unwrap().sidebar.collapsed;
        assert!(collapsed.contains(sidebar::group::Key::Pinned));
    }

    #[test]
    fn an_archived_channel_can_only_be_read() {
        let mut org = fixture::org();
        for stream in &mut org.streams[..2] {
            stream.is_archived = true;
        }
        let mut canard = canard(vec![org]);
        assert!(shows(&canard, "This channel is archived."));
        assert!(shows(&canard, "The north light is out again."));
        press(&mut canard, "Archived");
        press(&mut canard, "boat repair");
        assert!(shows(&canard, "Spare propeller"));
        assert!(!shows(&canard, "New Post"));
    }

    #[test]
    fn a_topic_of_the_sidebar_has_an_arrow_that_returns_to_the_posts() {
        const TITLE: &str = "The Heron takes on water";

        let mut canard = canard(vec![fixture::org()]);
        let _ = canard.update(panes(panes::Message::Sidebar(
            sidebar::Message::SelectTopic {
                stream_id: fixture::FORUM,
                topic: TITLE.into(),
            },
        )));
        assert_eq!(place(&canard), Some((fixture::FORUM, Some(TITLE.into()))));
        assert!(!shows(&canard, "New Post"));
        press(&mut canard, testing::symbol("arrow_left"));
        assert!(shows(&canard, "New Post"));
    }

    #[test]
    fn a_title_filters_the_posts_and_may_not_be_used_twice() {
        let mut canard = canard(vec![fixture::org()]);
        press(&mut canard, "boat repair");
        let title = |title: &str| panes(panes::Message::Forum(forum::Message::Title(title.into())));
        let _ = canard.update(title("heron"));
        assert!(shows(&canard, "The Heron takes on water"));
        assert!(!shows(&canard, "Spare propeller"));
        let _ = canard.update(title("oars"));
        press(&mut canard, "New Post");
        assert!(shows(&canard, "A post with this title already exists."));
    }

    #[test]
    fn posting_in_a_channel_without_topics_adds_none() {
        let mut canard = canard(vec![fixture::org()]);
        press(&mut canard, "general");
        let org = &mut canard.orgs[0];
        let panes = org.panes.as_mut().unwrap();
        let loaded = sidebar::Message::TopicsLoaded {
            stream_id: 3,
            topics: Ok(Vec::new()),
        };
        panes.sidebar.update(loaded);
        let own = canard_model::message::Message {
            stream_id: Some(3),
            ..fixture::message(70, 1, "", fixture::NOW, "Good morning")
        };
        let _ = org.arrange_channel();
        let _ = org.handle_event(event_queue::Event::Message(own));
        assert!(shows(&canard, "Good morning"));
        for words in ["general chat", "Posting in"] {
            assert!(!shows(&canard, words), "{words}");
        }
        assert!(!shows(&canard, " started a thread: "));
    }

    #[test]
    fn a_topic_in_the_sidebar_opens_in_another_channel() {
        let mut canard = canard(vec![fixture::org()]);
        let topic = fixture::posts()[1].0.name.clone();
        let mut ui = testing::view(canard.view(), WINDOW);
        ui.click(topic.as_str()).unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = canard.update(message);
        }
        let panes = canard.orgs[0].panes.as_ref().unwrap();
        assert_eq!(panes.sidebar.channel(), Some(fixture::FORUM));
        assert_eq!(panes.chat.selected_topic, Some(topic));
    }

    #[test]
    fn an_organization_without_a_register_response_is_connecting() {
        let canard = canard(vec![org::Org::new(org::Id(0), fixture::account())]);
        assert!(shows(&canard, "Connecting to Zulip..."));
    }

    #[test]
    fn choosing_an_organization_opens_it() {
        let mut other = fixture::org();
        other.info.name = "Quarry".into();
        let mut canard = canard(vec![fixture::org(), other]);
        press(&mut canard, "Q");
        assert_eq!(canard.active_org, 1);
        press(&mut canard, testing::symbol("plus"));
        assert!(shows(&canard, "Sign in to Zulip"));
        press(&mut canard, "Cancel");
        assert!(!shows(&canard, "Sign in to Zulip"));
    }

    /// Add messages with images of all kinds. Returns the message that opens
    /// one of them.
    fn share_pictures(canard: &mut Canard) -> gallery::Message {
        let id = canard.orgs[0].id;
        let server = canard.orgs[0].account.server_url.clone();
        let path = |name: &str| {
            let link = format!("/user_uploads/2/{name}");
            canard_client::upload::Path::parse(&server, &link).unwrap()
        };
        let opened = canard.orgs[0].panes.as_mut().unwrap();
        for (name, width, height) in [
            ("pier.png", 1200, 800),
            ("wide.png", 1600, 260),
            ("tall.png", 200, 1200),
            ("dot.png", 14, 14),
        ] {
            let picture = image::RgbImage::from_fn(width, height, |x, y| {
                let part = |at: u32, of: u32| (at * 200 / of) as u8;
                image::Rgb([40 + part(x, width), 90, 240 - part(y, height)])
            });
            opened
                .gallery
                .keep(&path(name), gallery::Bitmap::small(picture.into()));
        }
        let failed = gallery::Message::Loaded {
            source: gallery::Source::Upload(path("gone.png")),
            result: Err(gallery::Failure::Download(canard_client::Error::TooLarge)),
        };
        let shown = gallery::Message::Shown(gallery::Source::Upload(path("gone.png")));
        for message in [shown, failed] {
            let _ = canard.update(panes(panes::Message::Gallery(message)));
        }
        let link = |name: &str| format!("[{name}](/user_uploads/2/{name})");
        let texts = [
            format!("The pier this morning:\n{}", link("pier.png")),
            format!("See {} for the whole shore.", link("wide.png")),
            format!(
                "{} {}\n{}",
                link("pier.png"),
                link("tall.png"),
                link("wide.png")
            ),
            format!(
                "{} {} {}",
                link("dot.png"),
                link("gone.png"),
                link("later.png")
            ),
        ];
        for (number, text) in (100..).zip(texts) {
            let time = fixture::NOW + number * 60;
            let message = fixture::message(number, 2 + number % 3, "", time, &text);
            let signal = event_queue::Signal::Dispatch(event_queue::Event::Message(message));
            let _ = canard.update(Message::EventQueue { id, signal });
        }
        let (topic, mut first) = fixture::posts().remove(0);
        first.content = format!("Two buckets an hour.\n{}", link("pier.png"));
        let loaded = forum::Message::Loaded(forum::cards::Loaded {
            stream_id: fixture::FORUM,
            topic: topic.name,
            result: Ok(forum::cards::Preview {
                first: Some(Box::new(first)),
                newest: None,
                answers: forum::cards::Answers::default(),
            }),
        });
        let _ = canard.update(panes(panes::Message::Forum(loaded)));
        let paths = [path("pier.png"), path("tall.png"), path("wide.png")];
        gallery::Message::Open(gallery::Selection::at(paths.into(), 0).unwrap())
    }

    /// Measures the speed of the emoji picker. The result is only meaningful in
    /// an optimized build.
    #[test]
    #[ignore = "measures"]
    fn the_picker_opens_and_scrolls_at_once() {
        use std::time::Instant;

        let start = Instant::now();
        let mut canard = canard(vec![fixture::org()]);
        canard.orgs[0].emoji = fixture::emoji();
        println!("prepare the names: {:?}", start.elapsed());
        let toggle = chat::reactions::Message::TogglePicker(8);
        let _ = canard.update(chat(chat::Message::Reactions(toggle)));
        let start = Instant::now();
        let view = canard.view();
        println!("build the view: {:?}", start.elapsed());
        let mut ui = testing::view(view, WINDOW);
        let theme = canard.theme();
        let start = Instant::now();
        ui.draw(&theme);
        println!("first frame: {:?}", start.elapsed());
        testing::hover(&mut ui, 900.0, 700.0);
        let mut longest = std::time::Duration::ZERO;
        for _ in 0..100 {
            let start = Instant::now();
            testing::scroll(&mut ui, -3.0);
            ui.draw(&theme);
            longest = longest.max(start.elapsed());
        }
        println!("the longest of 100 frames that scroll: {longest:?}");
        let start = Instant::now();
        let found = canard.orgs[0].emoji.catalog.search("a").len();
        println!("search {found}: {:?}", start.elapsed());
    }

    /// Saves pictures of every screen at 1x and 2x: `PREVIEW=/some/folder
    /// THEME=dark cargo test previews -- --ignored`.
    #[test]
    #[ignore = "writes pictures for a person to look at"]
    fn previews() {
        let folder = std::path::PathBuf::from(std::env::var_os("PREVIEW").unwrap());
        // `ONLY` limits the pictures to those whose name starts with it.
        let only = std::env::var("ONLY").ok();
        let save = |name: &str, canard: &Canard, size: (f32, f32), pointer: Option<(f32, f32)>| {
            if only.as_ref().is_some_and(|only| !name.starts_with(only)) {
                return;
            }
            for scale in [1, 2] {
                let view = canard.view();
                let theme = canard.theme();
                let picture = testing::picture(view, size, pointer, &theme, f32::from(scale as u8));
                let path = folder.join(format!("{name}@{scale}x.png"));
                let format = image::ColorType::Rgba8;
                image::save_buffer(path, &picture.pixels, picture.width, picture.height, format)
                    .unwrap();
            }
        };
        let theme = std::env::var("THEME").unwrap_or_else(|_| "dark".into());
        let canard = |orgs| {
            let mut canard = canard(orgs);
            let choice = appearance::Choice::Fixed(appearance::Pick::BuiltIn(theme.clone()));
            canard
                .appearance
                .update(appearance::Message::Choose(choice));
            canard
        };
        let narrow = (760.0, 900.0);

        let mut other = fixture::org();
        other.info.name = "Quarry Lane".into();
        let mut org = fixture::org();
        org.folders = [(1, "Harbor office"), (2, "On the water")]
            .map(|(id, name)| Folder {
                id,
                name: name.into(),
                order: id,
                is_archived: false,
            })
            .to_vec();
        org.streams[0].is_announcements = true;
        for (stream, folder) in org.streams.iter_mut().zip([1, 2, 1, 2]) {
            stream.folder_id = Some(folder);
        }
        org.streams.push(fixture::channel(6, "rules", ""));
        org.streams[5].folder_id = Some(1);
        org.streams.push(fixture::channel(7, "old-timetables", ""));
        org.streams[6].is_archived = true;
        let mut main = canard(vec![org, other]);
        for (user, role) in [
            (0, Role::Administrator),
            (1, Role::Owner),
            (2, Role::Moderator),
        ] {
            main.orgs[0].users[user].role = role;
        }
        main.orgs[0].users[3].is_bot = true;
        main.orgs[0].emoji = fixture::emoji();
        for code in ["1", "2"] {
            let event = event_queue::Event::Reaction {
                message_id: 8,
                reaction: Reaction {
                    emoji_name: "drawn".into(),
                    emoji_code: code.into(),
                    kind: emoji::Kind::Custom,
                    user_id: 2,
                },
                op: event_queue::reaction::Op::Add,
            };
            let _ = main.orgs[0].handle_event(event);
        }
        save("chat", &main, WINDOW, Some((700.0, 960.0)));
        save("hint", &main, WINDOW, Some((893.0, 936.0)));
        save("wide", &main, (1440.0, 900.0), None);
        save("narrow", &main, narrow, None);

        let _ = main.update(chat(chat::Message::Reactions(
            chat::reactions::Message::TogglePicker(8),
        )));
        save("emoji", &main, WINDOW, Some((700.0, 700.0)));
        save("emoji-edge", &main, (760.0, 420.0), None);
        for (name, query) in [("emoji-search", "heart"), ("emoji-none", "xyzzy")] {
            let search = chat::reactions::Message::Search(query.into());
            let _ = main.update(chat(chat::Message::Reactions(search)));
            save(name, &main, WINDOW, Some((700.0, 700.0)));
        }
        let _ = main.update(chat(chat::Message::Reactions(
            chat::reactions::Message::ClosePicker,
        )));
        let _ = main.update(chat(chat::Message::StartReply(chat::composer::Reply {
            message_id: 8,
            sender: "Imke Brandt".into(),
            content: "hello".into(),
            ..Default::default()
        })));
        let _ = main.update(chat(chat::Message::SelectTopic("night shift".into())));
        save("narrowed", &main, WINDOW, None);
        let formatted = canard_model::message::Message {
            stream_id: Some(1),
            ..fixture::message(
                90,
                2,
                "night shift",
                fixture::NOW,
                "# Heading \u{1F986}\nPlain, **bold**, *slanted*, ***both***, `code` and \
                 [a link](https://example.com), 1234567890\n\n1. First *thing*\n2. Second\n\n\
                 - A point\n\n> A quote \u{1F680} with a picture in it\n\n```\nlet x = 1;\n```",
            )
        };
        let signal = event_queue::Signal::Dispatch(event_queue::Event::Message(formatted));
        let id = main.orgs[0].id;
        let _ = main.update(Message::EventQueue { id, signal });
        let words = "Tighter letters, and where the selection ends 1234567890";
        for edit in [
            text_editor::Action::Edit(text_editor::Edit::Paste(words.to_owned().into())),
            text_editor::Action::SelectAll,
        ] {
            let typed = chat::composer::Message::Typed(edit);
            let _ = main.update(chat(chat::Message::Composer(typed)));
        }
        save("formatted", &main, WINDOW, None);
        let _ = main.update(settings(settings::Message::Open));
        save("settings", &main, WINDOW, None);
        save("settings-narrow", &main, narrow, None);
        let open = settings::Message::Select(settings::Section::Theme);
        let _ = main.update(settings(open));
        save("appearance", &main, WINDOW, None);
        let follow = |follows| appearance::Message::FollowDevice(follows);
        let is_light = scheme::find(&theme).is_some_and(|it| it.mode == Mode::Light);
        let mode = if is_light { Mode::Light } else { Mode::Dark };
        main.appearance
            .update(appearance::Message::Device(Some(mode)));
        main.appearance.update(follow(true));
        save("appearance-device", &main, WINDOW, None);
        main.appearance.update(follow(false));
        save("appearance-narrow", &main, narrow, None);
        let _ = main.update(settings(settings::Message::Account(
            settings::account::Message::SignOut,
        )));
        save("sign-out", &main, WINDOW, None);
        let _ = main.update(settings(settings::Message::Cancel));
        let _ = main.update(panes(panes::Message::Sidebar(sidebar::Message::Select(2))));
        for (topic, mut first) in fixture::posts().into_iter().skip(2) {
            first.content = "\u{1F980} Support copying the words and the plain text \u{1F389} \
                             together, as every other program that we have here already does"
                .into();
            let loaded = forum::Message::Loaded(forum::cards::Loaded {
                stream_id: fixture::FORUM,
                topic: topic.name,
                result: Ok(forum::cards::Preview {
                    first: Some(Box::new(first)),
                    newest: None,
                    answers: forum::cards::Answers::default(),
                }),
            });
            let _ = main.update(panes(panes::Message::Forum(loaded)));
        }
        save("forum", &main, WINDOW, Some((700.0, 220.0)));
        save("forum-narrow", &main, narrow, None);
        for message in [
            forum::Message::Title("Oars".into()),
            forum::Message::Compose,
        ] {
            let _ = main.update(panes(panes::Message::Forum(message)));
        }
        save("forum-new", &main, WINDOW, None);
        let _ = main.update(panes(panes::Message::Sidebar(sidebar::Message::Select(3))));
        save("loading", &main, WINDOW, None);
        main.orgs[0].panes = Some(Panes::new("https://harbor.example"));
        save("closed", &main, WINDOW, None);

        let connecting = canard(vec![org::Org::new(org::Id(0), fixture::account())]);
        save("connecting", &connecting, WINDOW, None);
        save("no-orgs", &canard(Vec::new()), WINDOW, None);

        let mut headed = canard(vec![fixture::org()]);
        headed.orgs[0].streams[0].description =
            "A place to have quick chats about `iced` with users of the **canard** app. \
             See [the book](https://book.iced.rs) or ask \u{1F986}, and read \
             `cargo doc --open` first"
                .into();
        save("header", &headed, WINDOW, None);
        save("header-wide", &headed, (1700.0, 700.0), None);
        save("header-narrow", &headed, (720.0, 700.0), None);
        press(&mut headed, testing::symbol("users"));
        headed.orgs[0].streams[0].is_muted = true;
        save("header-hidden", &headed, WINDOW, None);
        let _ = headed.update(panes(panes::Message::Sidebar(
            sidebar::Message::SelectTopic {
                stream_id: fixture::OPEN,
                topic: "night shift".into(),
            },
        )));
        press(&mut headed, testing::symbol("users"));
        save("header-topic", &headed, WINDOW, None);
        let over = panes::header::Message::ToggleMembers(window::Room::Over);
        let _ = headed.update(panes(panes::Message::Header(over)));
        save("header-members-over", &headed, (720.0, 700.0), None);

        menus::previews(&folder, only.as_deref(), canard(vec![fixture::org()]));

        let mut beside = canard(vec![fixture::org()]);
        let open = || chat::Message::SelectTopic("night shift".into());
        let _ = beside.update(chat(open()));
        save("beside-chat", &beside, WINDOW, None);
        save("beside-narrow", &beside, (900.0, 700.0), None);
        let _ = beside.update(panes(panes::Message::Sidebar(sidebar::Message::Select(2))));
        for (topic, first) in fixture::posts() {
            let first = canard_model::message::Message {
                stream_id: Some(2),
                topic: topic.name,
                ..first
            };
            let panes = beside.orgs[0].panes.as_mut().unwrap();
            panes.chat.insert_message(first);
        }
        let post = fixture::posts()[1].0.name.clone();
        let _ = beside.update(panes(panes::Message::Forum(panes::forum::Message::Open(
            post,
        ))));
        save("beside", &beside, (1440.0, 900.0), None);

        let mut shared = canard(vec![fixture::org()]);
        let open = share_pictures(&mut shared);
        save("pictures", &shared, WINDOW, None);
        save("pictures-narrow", &shared, narrow, None);
        let _ = shared.update(panes(panes::Message::Gallery(open)));
        save("picture-open", &shared, WINDOW, None);
        let _ = shared.update(panes(panes::Message::Gallery(gallery::Message::Close)));
        let _ = shared.update(panes(panes::Message::Sidebar(sidebar::Message::Select(2))));
        save("pictures-forum", &shared, WINDOW, None);
    }
}
