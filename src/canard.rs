//! The whole app: its organizations, and what is on the screen.

use std::time::Duration;

use canard_client::Client;
use canard_client::Secret;
use canard_client::event_queue;
use ui::component::switcher::Step;
use ui::component::{
    self, anchor, composer, context, modal, notice, organization, people, shortcuts, window,
};
use ui::runtime::{self, Subscription, Task, device, event, menu, time};
use ui::theme::scheme::Mode;
use ui::{Element, Theme, Widget};

use crate::app;
use crate::app::chat::{self, Base};
use crate::app::context::dialog;
use crate::appearance;
use crate::auth;
use crate::cache;
use crate::edition;
use crate::embeds;
use crate::home;
use crate::menubar;
use crate::notification;
use crate::org;
use crate::picture;
use crate::placement;
use crate::session;
use crate::shortcut;
use crate::switcher;
use crate::update;
use crate::update::installation::Obstacle;
use crate::visit;

enum Screen {
    Auth(auth::Auth),
    /// One or more orgs are loading or loaded.
    Main,
}

/// The state of the whole app.
pub struct Canard {
    screen: Screen,
    orgs: Vec<org::Org>,
    active_org: usize,
    /// The direct messages of all organizations.
    home: home::State,
    /// Where it is typed where to go, while that is open.
    switcher: Option<switcher::State>,
    /// Whether the keyboard shortcuts are listed.
    is_listing: bool,
    /// The id of the next organization.
    next_id: u64,
    /// The time, to the minute, for what a view tells about it.
    now: i64,
    /// Whether the window has the keyboard, so that someone looks at it.
    is_focused: bool,
    appearance: appearance::State,
    visits: visit::Visits,
    /// Where the window is.
    placement: placement::State,
    notification: notification::State,
    update: update::State,
    /// The item that looks for updates, in the menu of the app.
    update_item: menubar::UpdateItem,
    /// What was clicked, for as long as its organization can not show it.
    sought: Option<notification::target::Target>,
    /// What went wrong with the saved accounts, as long as it is told.
    trouble: Option<&'static str>,
    /// The accounts of those who signed out that are still saved.
    gone: Vec<session::Account>,
}

/// What happens in the app.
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
    /// Someone pressed a shortcut.
    Shortcut(shortcut::Action),
    Switcher(switcher::Message),
    /// List the shortcuts no longer.
    CloseShortcuts,
    /// Open the menu of an organization.
    OpenMenu(usize),
    AddAccount,
    /// The system opened an address for the app. There can be a key in it.
    UrlReceived(Secret),
    Appearance(appearance::Message),
    Notification(notification::Message),
    /// About new versions of the app.
    Update(update::Message),
    Menu(menubar::Message),
    /// A minute went by.
    Tick,
    /// The window has the keyboard now, or not any longer.
    Focused(bool),
    /// The window was moved, or opens or closes.
    Placement(placement::Message),
    /// What went wrong with the saved accounts was read.
    CloseTrouble,
}

impl Canard {
    /// Start with the accounts that are saved.
    pub fn new() -> (Self, Task<Message>) {
        let session::Saved { accounts, trouble } = session::open();
        let trouble = trouble.map(|trouble| match trouble {
            session::Trouble::Damaged => "Your saved accounts were damaged. Sign in again.",
            session::Trouble::Unreadable => "Couldn't read your saved accounts.",
        });
        let (notification, heard) = notification::State::start();
        let (update, waited) = update::State::start();
        let (update_item, listed) = menubar::UpdateItem::new();
        // Where something else brings the updates, there is no use for it.
        let listed = match update.obstacle() {
            Some(Obstacle::Unmanaged) => Task::none(),
            _ => listed,
        };
        let start = Task::batch([
            device::mode().map(device_mode),
            heard.map(Message::Notification),
            waited.map(Message::Update),
            listed.map(Message::Menu),
        ]);

        if accounts.is_empty() {
            let auth = auth::Auth::new();
            let start = Task::batch([start, auth.focus().map(Message::Auth)]);
            return (
                Self {
                    screen: Screen::Auth(auth),
                    orgs: Vec::new(),
                    active_org: 0,
                    home: home::State::default(),
                    switcher: None,
                    is_listing: false,
                    next_id: 0,
                    now: app::chat::time::now(),
                    is_focused: false,
                    appearance: appearance::State::load(),
                    visits: visit::Visits::load(),
                    placement: placement::State::load(),
                    notification,
                    update,
                    update_item,
                    sought: None,
                    trouble,
                    gone: Vec::new(),
                },
                start,
            );
        }

        let mut canard = Self {
            screen: Screen::Main,
            orgs: Vec::with_capacity(accounts.len()),
            active_org: 0,
            home: home::State::default(),
            switcher: None,
            is_listing: false,
            next_id: 0,
            now: app::chat::time::now(),
            is_focused: false,
            appearance: appearance::State::load(),
            visits: visit::Visits::load(),
            placement: placement::State::load(),
            notification,
            update,
            update_item,
            sought: None,
            trouble,
            gone: Vec::new(),
        };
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

        (canard, Task::batch(tasks))
    }

    /// Add the org of a saved account and start its event queue. An org that
    /// already uses that account goes on with the new key, and with all that
    /// is written or on its way in it. Does NOT touch `self.active_org` or
    /// `self.screen`; callers handle those.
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

    /// Where the org is that uses this account.
    fn position(&self, account: &session::Account) -> Option<usize> {
        self.orgs
            .iter()
            .position(|org| org.account.is_same(account))
    }

    /// Remember an account, and open its org.
    fn sign_in(&mut self, account: session::Account) -> Task<Message> {
        self.active_org = self.position(&account).unwrap_or(self.orgs.len());
        let mut held = self.accounts();
        match held.get_mut(self.active_org) {
            Some(old) => old.clone_from(&account),
            None => held.push(account.clone()),
        }
        self.gone.retain(|gone| !gone.is_same(&account));
        self.keep_accounts(
            &held,
            "Couldn't save your account. You'll have to sign in again next time.",
        );
        self.screen = Screen::Main;
        self.home.leave();
        self.add_org(account)
    }

    fn accounts(&self) -> Vec<session::Account> {
        self.orgs.iter().map(|org| org.account.clone()).collect()
    }

    /// Save the accounts that are `held`, and not those that are gone. If that
    /// does not work, `failure` says so.
    fn keep_accounts(&mut self, held: &[session::Account], failure: &'static str) {
        self.trouble = match session::keep(held, &self.gone) {
            Ok(trouble) => {
                self.gone.clear();
                trouble.map(|_| "Your accounts file was damaged and has been replaced.")
            }
            Err(err) => {
                tracing::error!("Failed to save the accounts: {err}");
                Some(failure)
            }
        };
    }

    /// Forget the account of an org, and leave it.
    fn sign_out(&mut self, id: org::Id) {
        let Some(position) = self.orgs.iter().position(|org| org.id == id) else {
            return;
        };
        // Its event queue ends with it, and so does what it loads.
        let org::Org {
            account, client, ..
        } = self.orgs.remove(position);
        self.home.forget(id);
        self.gone.push(account.clone());
        self.keep_accounts(
            &self.accounts(),
            "Couldn't remove your account from this computer.",
        );
        cache::forget(&account);
        org::kept::forget(&account);
        // Others on the server have the same pictures.
        let is_same = |one: &str, other: &str| {
            cache::filename_for(one).eq_ignore_ascii_case(&cache::filename_for(other))
        };
        let mut others = self.orgs.iter();
        if !others.any(|org| is_same(&org.account.server_url, &account.server_url)) {
            picture::forget(&account.server_url);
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

    /// The organization whose parts are in view. That of the open direct
    /// conversation comes first, and the page of all people belongs to none,
    /// so that any will do that has said who is signed in.
    fn here(&self) -> usize {
        if let Some(open) = self.home.shown() {
            let position = self.orgs.iter().position(|org| org.id == open.org);
            return position.unwrap_or(self.active_org);
        }
        let is_known = |org: &org::Org| org.self_user.is_some() && org.app.is_some();
        if !self.home.is_shown() || self.orgs.get(self.active_org).is_some_and(is_known) {
            return self.active_org;
        }
        let known = self.orgs.iter().position(is_known);
        known.unwrap_or(self.active_org)
    }

    /// The place in view, which is none on the page of all people.
    fn place(&self) -> Option<(&org::Org, chat::Place)> {
        if self.home.is_shown() && self.home.shown().is_none() {
            return None;
        }
        let org = self.orgs.get(self.here())?;
        let place = org.app.as_ref()?.place()?;
        Some((org, place))
    }

    /// The same, to leave it out of where one can go.
    fn goal(&self) -> Option<switcher::Goal> {
        let (org, place) = self.place()?;
        Some(switcher::Goal {
            org: org.id,
            place: Some(place),
        })
    }

    /// Make room for a dialog on top of what is there. Returns whether there
    /// is any: it waits while something else is asked.
    fn make_room(&mut self) -> bool {
        let is_asking = |app: &app::App| app.context.dialog().is_some() || app.settings.is_asking();
        let mut apps = self.orgs.iter().filter_map(|org| org.app.as_ref());
        if !matches!(self.screen, Screen::Main) || apps.any(is_asking) {
            return false;
        }
        self.switcher = None;
        self.is_listing = false;
        self.home.close_picker();
        for app in self.orgs.iter_mut().filter_map(|org| org.app.as_mut()) {
            app.context.close();
        }
        true
    }

    /// List the shortcuts, or stop that.
    fn list(&mut self) {
        let is_listing = self.is_listing;
        self.is_listing = self.make_room() && !is_listing;
    }

    /// Ask where to go, or stop asking.
    fn switch(&mut self) -> Task<Message> {
        let is_asking = self.switcher.take().is_some();
        if is_asking || !self.make_room() {
            return Task::none();
        }
        let open = self.goal();
        self.switcher = Some(switcher::State::new(
            &self.orgs,
            &self.visits,
            open.as_ref(),
        ));
        let topics = switcher::load(&mut self.orgs);
        topics.map(|(id, message)| Message::Org {
            id,
            msg: org::Message::App(app::Message::Stream(message)),
        })
    }

    /// Go somewhere as with a press in the sidebar, and to where one writes
    /// there. What lies over the window makes way.
    fn go(&mut self, goal: switcher::Goal) -> Task<Message> {
        let switcher::Goal { org: id, place } = goal;
        let Some(position) = self.orgs.iter().position(|org| org.id == id) else {
            return Task::none();
        };
        for app in self.orgs.iter_mut().filter_map(|org| org.app.as_mut()) {
            app.uncover();
        }
        let visit = match place {
            None => return self.handle(Message::SelectOrg(position)),
            Some(chat::Place::Direct(people)) => {
                let conversation = home::Conversation { org: id, people };
                let opened = self.handle(Message::Home(home::Message::Open(conversation)));
                let shown = home::reveal(&self.home, &self.orgs).map(Message::Home);
                return Task::batch([opened, shown]);
            }
            Some(place) => app::Message::Visit(place),
        };
        self.active_org = position;
        self.home.leave();
        let opened = self.handle(Message::Org {
            id,
            msg: org::Message::App(visit),
        });
        let app = self.orgs[position].app.as_ref();
        let pane = app.map_or(chat::Pane::Main, |app| app.chat.pane());
        Task::batch([opened, window::reveal_open(), write(pane)])
    }

    /// Whether something lies over the place in view, or that is the login.
    fn is_covered(&self) -> bool {
        let mut apps = self.orgs.iter().filter_map(|org| org.app.as_ref());
        !matches!(self.screen, Screen::Main)
            || self.switcher.is_some()
            || self.is_listing
            || self.home.picker().is_some()
            || apps.any(app::App::is_covered)
    }

    /// Go to the place above or below this one in the sidebar.
    fn step(&mut self, step: Step, only_unread: bool) -> Task<Message> {
        let goal = if self.home.is_shown() {
            let next = home::next(&self.home, &self.orgs, step, only_unread);
            next.map(|it| (it.org, chat::Place::Direct(it.people)))
        } else {
            let org = self.orgs.get(self.active_org);
            org.and_then(|org| {
                let app = org.app.as_ref()?;
                let (streams, open) = (&app.streams, app.place());
                let next = app::stream::next(streams, org, open.as_ref(), step, only_unread)?;
                Some((org.id, next))
            })
        };
        goal.map_or_else(Task::none, |(org, place)| {
            let place = Some(place);
            self.go(switcher::Goal { org, place })
        })
    }

    /// Keep what is open for the next start.
    fn remember(&mut self) {
        let mut visits = self.visits.clone();
        if let Some(org) = self.orgs.get(self.active_org) {
            visits.enter(&org.account);
        }
        if let Some(app) = self.orgs.get(self.here()).and_then(|it| it.app.as_ref()) {
            visits.section = app.settings.section.or(visits.section);
            visits.hides_profile = app.profile.is_hidden;
        }
        visits.is_home = self.home.is_shown();
        if let Some((org, place)) = self.place() {
            visits.see(&org.account, &place, self.now);
        }
        visits.converse(self.home.open().and_then(|open| {
            let org = self.orgs.iter().find(|org| org.id == open.org)?;
            Some((&org.account, &open.people))
        }));
        for org in &mut self.orgs {
            if let Some(spot) = org.spot() {
                visits.open(&org.account, spot);
            }
            // These are the same in every organization.
            if let Some(app) = &mut org.app {
                app.settings.section = visits.section;
                app.profile.is_hidden = visits.hides_profile;
            }
        }
        if visits != self.visits {
            visits.save();
            self.visits = visits;
        }
    }

    /// React to a message, and keep what is open for the next start.
    pub fn update(&mut self, message: Message) -> Task<Message> {
        let before: Vec<_> = self
            .orgs
            .iter()
            .map(|org| (org.id, org.base().cloned()))
            .collect();
        let task = self.handle(message);
        self.home.check(&self.orgs);
        if self.switcher.is_some() {
            let open = self.goal();
            if let Some(switcher) = &mut self.switcher {
                switcher.follow(&self.orgs, &self.visits, open.as_ref());
            }
        }
        let went = self.follow(&before);
        let aligned = self.align();
        let settled = self.settle();
        let read = self.look();
        self.notification.settle(&self.orgs);
        self.remember();
        self.update_item.enable(self.organization().is_some());
        let left = self.leave();
        Task::batch([task, went, aligned, settled, read, left])
    }

    /// Quit for a new version if the person wants that, once nothing is on its
    /// way any more. What is written goes on after the start.
    fn leave(&mut self) -> Task<Message> {
        if !self.update.is_leaving() || self.orgs.iter().any(org::Org::is_sending) {
            return Task::none();
        }
        match self.orgs.iter().try_for_each(org::Org::keep_unsent) {
            Ok(()) if self.update.replace() => return runtime::exit(),
            Ok(()) => {}
            Err(error) => {
                tracing::error!("Drafts were not saved: {}", error.kind());
                self.update.stay(update::Refusal::Drafts);
            }
        }
        self.orgs.iter().for_each(org::Org::drop_unsent);
        Task::none()
    }

    /// Go along if an organization went from a channel to a direct
    /// conversation or back, as with "Message" in the menu of a person. This
    /// is what was open `before`.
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

    /// Have the organization in view show what is open: the direct
    /// conversation, or else its channel.
    fn align(&mut self) -> Task<Message> {
        let open = self.home.shown().cloned();
        let position = match &open {
            Some(open) => self.orgs.iter().position(|org| org.id == open.org),
            None if self.home.is_shown() => None,
            None => Some(self.active_org),
        };
        let Some(org) = position.and_then(|it| self.orgs.get_mut(it)) else {
            return Task::none();
        };
        let id = org.id;
        let aligned = match open {
            Some(open) => org.converse(&open.people),
            None => org.leave_direct(),
        };
        aligned.map(move |msg| Message::Org { id, msg })
    }

    /// Have the open channels show their own chats, or their posts.
    fn settle(&mut self) -> Task<Message> {
        let settled = self.orgs.iter_mut().map(|org| {
            let id = org.id;
            org.settle_channel()
                .map(move |msg| Message::Org { id, msg })
        });
        Task::batch(settled)
    }

    /// Mark what is in view as read, if someone looks at it, and tell others
    /// of what is being written.
    fn look(&mut self) -> Task<Message> {
        let is_looking = self.is_focused && matches!(self.screen, Screen::Main);
        // Nothing can be read on the page of all people.
        let is_page = self.home.is_shown() && self.home.shown().is_none();
        let here = self.here();
        let mut tasks = Vec::new();
        for (position, org) in self.orgs.iter_mut().enumerate() {
            let id = org.id;
            let read = org.look(is_looking && !is_page && position == here);
            let told = org.follow_typing();
            tasks.push(Task::batch([read, told]).map(move |msg| Message::Org { id, msg }));
        }
        Task::batch(tasks)
    }

    /// Tell of what is new in an organization, unless the person sees it.
    fn tell(&mut self, id: org::Id, news: Vec<notification::News>) -> Task<Message> {
        let is_looking = self.is_focused && matches!(self.screen, Screen::Main);
        let is_page = self.home.is_shown() && self.home.shown().is_none();
        let is_here =
            is_looking && !is_page && self.orgs.get(self.here()).is_some_and(|it| it.id == id);
        let several = self.orgs.len() > 1;
        let Some(org) = self.orgs.iter().find(|org| org.id == id) else {
            return Task::none();
        };
        let told = news.into_iter().map(|mut news| {
            news.post.is_in_view = is_here && org.is_open(&news.place);
            self.notification.hear(news, org, several)
        });
        Task::batch(told).map(Message::Notification)
    }

    /// Open what a notification is about. It waits for an organization that is
    /// still connecting, and is forgotten with one that is gone.
    fn seek(&mut self, target: notification::target::Target) -> Task<Message> {
        let position = self.orgs.iter().position(|org| target.is_of(&org.account));
        let Some(org) = position.and_then(|position| self.orgs.get(position)) else {
            return Task::none();
        };
        if org.app.is_none() {
            self.sought = Some(target);
            return Task::none();
        }
        let id = org.id;
        let now = target
            .message
            .and_then(|id| org.unread.place_of(id).cloned());
        let place = now.or(target.place()).map(chat::Place::from);
        let went = self.go(switcher::Goal {
            org: id,
            place: place.clone(),
        });
        let Some((place, message)) = place.zip(target.message) else {
            return went;
        };
        let msg = org::Message::App(app::Message::GoTo { place, id: message });
        Task::batch([went, self.handle(Message::Org { id, msg })])
    }

    /// Open a menu, and close every other.
    fn open_menu(&mut self, id: org::Id, target: app::context::Target) {
        for org in &mut self.orgs {
            if let Some(app) = &mut org.app {
                app.context.close();
            }
        }
        let org = self.orgs.iter_mut().find(|org| org.id == id);
        if let Some(app) = org.and_then(|org| org.app.as_mut()) {
            app.context.open(target);
        }
    }

    /// Load the picture of a person.
    fn request_avatar(&mut self, id: org::Id, user_id: i64) -> Task<Message> {
        let org = self.orgs.iter_mut().find(|org| org.id == id);
        org.map_or_else(Task::none, |org| {
            let asked = org.handle_avatar_request(user_id);
            asked.map(move |msg| Message::Org { id, msg })
        })
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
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
                match &signal {
                    event_queue::Signal::Connected(initial) => {
                        tracing::info!(
                            "Org {id:?} connected: {} streams, {} users",
                            initial.subscriptions.len(),
                            initial.realm_users.len()
                        );
                    }
                    event_queue::Signal::Disconnected => {
                        tracing::warn!("Org {id:?} event queue disconnected, reconnecting");
                    }
                    _ => {}
                }
                let news = match &signal {
                    event_queue::Signal::Dispatch(event_queue::Event::Message(message)) => {
                        let now = app::chat::time::now();
                        let news = notification::News::arrived(message, org.me(), now);
                        news.into_iter().collect()
                    }
                    event_queue::Signal::Connected(initial) => {
                        let last = org.last_heard;
                        let listed = initial.unread.iter().map(|it| {
                            let place = it.place.clone();
                            notification::News::listed(it.id, place, it.is_mention, last)
                        });
                        listed.collect()
                    }
                    _ => Vec::new(),
                };
                let handled = org.handle_signal(signal);
                let handled = handled.map(move |msg| Message::Org { id, msg });
                let told = self.tell(id, news);
                let sought = self.sought.take();
                let opened = sought.map_or_else(Task::none, |target| self.seek(target));
                Task::batch([handled, told, opened])
            }
            Message::Notification(message) => {
                let Some(target) = self.notification.update(message, &self.orgs) else {
                    return Task::none();
                };
                Task::batch([runtime::window::present(), self.seek(target)])
            }
            Message::Update(msg) => self.update.update(msg).map(Message::Update),
            Message::Org { id, msg } => {
                let Some(org) = self.orgs.iter_mut().find(|org| org.id == id) else {
                    return Task::none();
                };
                let muted = move |answer| Message::Org {
                    id,
                    msg: org::Message::Muted(answer),
                };
                let chosen = move |answer| Message::Org {
                    id,
                    msg: org::Message::Chosen(answer),
                };
                let unread = move |message| Message::Org {
                    id,
                    msg: org::Message::Unread(message),
                };
                match msg {
                    org::Message::IconLoaded(handle) => {
                        org.set_icon(handle);
                        Task::none()
                    }
                    org::Message::AvatarLoaded { user_id, handle } => {
                        org.record_avatar(user_id, handle);
                        Task::none()
                    }
                    org::Message::Emoji(message) => {
                        org.update_emoji(message);
                        Task::none()
                    }
                    org::Message::Unread(message) => org.update_unread(message).map(unread),
                    org::Message::Seen(message) => {
                        let told = org.update_seen(message);
                        told.map(move |it| Message::Org {
                            id,
                            msg: org::Message::Seen(it),
                        })
                    }
                    org::Message::Dated(times) => {
                        org.take_times(times);
                        Task::none()
                    }
                    org::Message::Muted(answer) => org.finish_mute(answer).map(muted),
                    org::Message::Chosen(answer) => org.finish_choice(answer).map(chosen),
                    org::Message::App(inner) => {
                        let Some(app) = org.app.as_mut() else {
                            return Task::none();
                        };
                        let action = app.update(inner, Some(&org.client));
                        let task = action.task.map(move |m| Message::Org {
                            id,
                            msg: org::Message::App(m),
                        });
                        let instruction_task = match action.instruction {
                            Some(app::Instruction::AvatarRequest(user_id)) => org
                                .handle_avatar_request(user_id)
                                .map(move |m| Message::Org { id, msg: m }),
                            Some(app::Instruction::Hear(place, value)) => {
                                org.choose(place, value).map(muted)
                            }
                            Some(app::Instruction::Wish(wish)) => org.grant(wish).map(chosen),
                            Some(app::Instruction::Read(place)) => {
                                org.read(&place, i64::MAX).map(unread)
                            }
                            Some(app::Instruction::Follow(link)) => {
                                let Some(message) = org.destination(&link) else {
                                    app::gallery::browse(&org.client, &link);
                                    return task;
                                };
                                let msg = org::Message::App(message);
                                let went = self.handle(Message::Org { id, msg });
                                return Task::batch([task, went]);
                            }
                            Some(app::Instruction::EditLast(pane)) => org
                                .edit_last(pane, self.now)
                                .map(move |msg| Message::Org { id, msg }),
                            Some(app::Instruction::Come) => {
                                let position = self.orgs.iter().position(|org| org.id == id);
                                self.active_org = position.unwrap_or(self.active_org);
                                self.home.leave();
                                Task::none()
                            }
                            Some(app::Instruction::Update(msg)) => {
                                self.update.update(msg).map(Message::Update)
                            }
                            Some(app::Instruction::Appearance(change)) => {
                                self.appearance.update(change);
                                if self.appearance.hides_previews {
                                    let apps = self.orgs.iter_mut();
                                    let apps = apps.filter_map(|org| org.app.as_mut());
                                    apps.for_each(|app| app.gallery.stay());
                                    embeds::Cache::shared().stop();
                                }
                                Task::none()
                            }
                            Some(app::Instruction::ForgetSites) => {
                                let apps = self.orgs.iter_mut();
                                let apps = apps.filter_map(|org| org.app.as_mut());
                                apps.for_each(|app| app.gallery.forget_sites());
                                Task::none()
                            }
                            Some(app::Instruction::Notification(change)) => {
                                let change = notification::Message::Change(change);
                                self.notification.update(change, &self.orgs);
                                Task::none()
                            }
                            Some(app::Instruction::CollapseGroups) => {
                                org.collapse_groups();
                                Task::none()
                            }
                            Some(app::Instruction::CopyAddress) => {
                                runtime::clipboard::write(org.account.server_url.clone()).discard()
                            }
                            Some(app::Instruction::OpenInBrowser) => {
                                if let Err(err) = open::that(&org.account.server_url) {
                                    tracing::warn!(
                                        "Failed to open the server in the browser: {err}"
                                    );
                                }
                                Task::none()
                            }
                            Some(app::Instruction::SignOut) => {
                                self.sign_out(id);
                                if let Screen::Auth(auth) = &self.screen {
                                    // Nobody is left who saw these links.
                                    let cleared = Task::future(forget_previews()).discard();
                                    return Task::batch([auth.focus().map(Message::Auth), cleared]);
                                }
                                Task::none()
                            }
                            Some(app::Instruction::TopicsUpdated { stream_id, count }) => {
                                tracing::debug!(
                                    "Topics updated for stream {stream_id}: {count} topics; persisting cache"
                                );
                                org.topic_counts.insert(stream_id, count);
                                org.persist();
                                Task::none()
                            }
                            Some(app::Instruction::Persist) => {
                                org.persist();
                                Task::none()
                            }
                            None => Task::none(),
                        };
                        Task::batch([task, instruction_task])
                    }
                }
            }
            Message::SelectOrg(index) => {
                for app in self.orgs.iter_mut().filter_map(|org| org.app.as_mut()) {
                    app.card = None;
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
                // The others are for what is below a dialog.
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
                        msg: org::Message::App(app::Message::Escape),
                    }),
                    None => Task::none(),
                },
                shortcut::Action::Search if self.home.is_shown() && self.home.open().is_none() => {
                    people::focus()
                }
                shortcut::Action::Search => {
                    let Some(id) = self.orgs.get(self.here()).map(|org| org.id) else {
                        return Task::none();
                    };
                    let open = app::search::Message::Open(window::Room::Over);
                    self.handle(Message::Org {
                        id,
                        msg: org::Message::App(app::Message::Search(open)),
                    })
                }
            },
            Message::CloseShortcuts => {
                self.is_listing = false;
                Task::none()
            }
            Message::Switcher(msg) => {
                let open = self.goal();
                let Some(switcher) = &mut self.switcher else {
                    return Task::none();
                };
                let action = switcher.update(msg, &self.orgs, &self.visits, open.as_ref());
                let followed = match action.instruction {
                    Some(switcher::Instruction::Go(goal)) => {
                        self.switcher = None;
                        self.go(goal)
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
                    self.open_menu(id, app::context::Target::Organization);
                }
                Task::none()
            }
            Message::AddAccount => {
                let auth = auth::Auth::with_cancel();
                let focus = auth.focus().map(Message::Auth);
                self.screen = Screen::Auth(auth);
                focus
            }
            // It is for nobody else.
            Message::UrlReceived(url) => self.update(Message::Auth(auth::Message::Returned(url))),
            Message::Appearance(msg) => {
                self.appearance.update(msg);
                Task::none()
            }
            Message::Menu(msg) => {
                let action = menubar::update(msg);
                // An item can act a moment after the organization it was for is gone.
                let here = self.here();
                let org = match self.screen {
                    Screen::Main => self.orgs.get_mut(here),
                    Screen::Auth(_) => None,
                };
                match (action.instruction, org) {
                    (Some(menubar::Instruction::Theme(choice)), _) => {
                        self.appearance.update(appearance::Message::Choose(choice));
                    }
                    (Some(menubar::Instruction::Shortcuts), _) => self.list(),
                    (Some(menubar::Instruction::Complete), _) => self.update_item.install(),
                    (Some(menubar::Instruction::CheckForUpdates), Some(org)) => {
                        org.open_about();
                        let look = update::Message::Look(update::Asker::Person);
                        return self.update.update(look).map(Message::Update);
                    }
                    (Some(menubar::Instruction::AddOrganization), _) => {
                        return self.update(Message::AddAccount);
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
            Message::CloseTrouble => {
                self.trouble = None;
                Task::none()
            }
            Message::Placement(message) => self.placement.update(message).map(Message::Placement),
            Message::Focused(is_focused) => {
                self.is_focused = is_focused;
                Task::none()
            }
            Message::Tick => {
                self.now = app::chat::time::now();
                Task::none()
            }
        }
    }

    /// Draw the window.
    pub fn view(&self) -> Element<'_, Message> {
        match &self.screen {
            Screen::Auth(auth) => {
                let auth = auth.view().map(Message::Auth).boxed();
                window::frame(
                    edition::NAME,
                    None,
                    self.with_update(self.with_trouble(auth)),
                )
            }
            Screen::Main => self.main(),
        }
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
        let Some(org) = self.orgs.get(self.here()) else {
            let empty = notice::empty("No organizations", Some("Click + to add one."));
            return window::frame(
                edition::NAME,
                None,
                self.with_dialogs(self.with_update(self.with_trouble(window::bare(rail(), empty)))),
            );
        };
        let content = org.app.as_ref().and_then(|app| {
            let route = move |message| Message::Org {
                id: org.id,
                msg: org::Message::App(message),
            };
            let look = self.manner();
            let sidebar = if is_home {
                let sidebar = home::sidebar(&self.home, &self.orgs);
                sidebar.map(Message::Home).boxed()
            } else {
                app::sidebar(app, org, self.now).map(route).boxed()
            };
            let page = if is_home && self.home.shown().is_none() {
                let page = home::page(&self.home, &self.orgs);
                page.map(Message::Home).boxed()
            } else {
                app::conversation(app, org, look).map(route).boxed()
            };
            let user_bar =
                app::user_bar(app, org, &self.appearance, &self.notification, &self.update)?;
            let user_bar = self.with_question(user_bar.map(route).boxed(), org);
            Some(window::panes(rail(), sidebar, user_bar, page))
        });
        let connecting = || {
            let words = org.account.server_url.as_str();
            self.with_update(window::bare(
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
        let content = self.with_trouble(content.unwrap_or_else(connecting));
        // It comes last, so that it lies over all others.
        let content = self.with_dialogs(content);
        let frame = window::frame(title, icon, content);
        // The list of reactions has the card on top of itself.
        let has_reactions = org.app.as_ref().is_some_and(|it| it.reacted().is_some());
        let frame = self.with_card(frame, org, !has_reactions);
        self.with_menu(frame, org)
    }

    /// What decides how messages are drawn.
    fn manner(&self) -> app::chat::Look<'_> {
        app::chat::Look {
            theme: self.appearance.theme(),
            inks: self.appearance.inks(),
            names: self.appearance.names,
            now: self.now,
            several: self.orgs.len() > 1,
            previews: !self.appearance.hides_previews,
        }
    }

    /// Lay what is asked over the window. Among the direct messages that can
    /// come from an organization other than the one that is `open`.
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
        let asked = [open].into_iter().chain(others).find_map(|org| {
            let asked = org.app.as_ref()?.context.dialog()?;
            Some((org.id, asked))
        });
        let Some((id, asked)) = asked else {
            return self.with_reactions(base, open);
        };
        let route = move |message| Message::Org {
            id,
            msg: org::Message::App(app::Message::Context(app::context::Message::Dialog(
                message,
            ))),
        };
        let view = move || dialog::view(asked).map(route).boxed();
        modal::ask(base, Some(view), route(dialog::Message::Dismiss))
    }

    /// Lay everyone who reacted to a message over the window, and on top of that
    /// the card of whom was pressed there.
    fn with_reactions<'a>(
        &'a self,
        base: Element<'a, Message>,
        org: &'a org::Org,
    ) -> Element<'a, Message> {
        let route = move |message| Message::Org {
            id: org.id,
            msg: org::Message::App(app::Message::Reacted(message)),
        };
        let reacted = org.app.as_ref().and_then(app::App::reacted);
        let view = reacted.map(|(reacted, message)| {
            move || {
                let view = app::reacted::view(reacted, message, org);
                self.with_card(view.map(route).boxed(), org, true)
            }
        });
        let on_close = route(app::reacted::Message::Close);
        modal::over(modal::Size::Medium, base, view, on_close)
    }

    /// Lay what asks where to go over the window, or the list of shortcuts.
    fn with_dialogs<'a>(&'a self, content: Element<'a, Message>) -> Element<'a, Message> {
        let view = self.switcher.as_ref().map(|state| {
            move || {
                let view = switcher::view(state, &self.orgs);
                view.map(Message::Switcher).boxed()
            }
        });
        let on_close = Message::Switcher(switcher::Message::Close);
        let content = ui::component::switcher::over(content, view, on_close);
        let sections = self.is_listing.then_some(shortcut::sections);
        shortcuts::over(content, sections, Message::CloseShortcuts)
    }

    /// Tell what went wrong with the saved accounts above `content`.
    fn with_trouble<'a>(&self, content: Element<'a, Message>) -> Element<'a, Message> {
        let trouble = self.trouble.map(|words| (words, Message::CloseTrouble));
        notice::above(trouble, content)
    }

    /// Lay the card of a person over the window, beside where they were pressed.
    /// It `is_here` unless something else has it.
    fn with_card<'a>(
        &'a self,
        frame: Element<'a, Message>,
        org: &'a org::Org,
        is_here: bool,
    ) -> Element<'a, Message> {
        let route = move |message| Message::Org {
            id: org.id,
            msg: org::Message::App(app::Message::Profile(message)),
        };
        let card = org.app.as_ref().filter(|_| is_here).and_then(|app| {
            let id = app.card.as_ref()?.id();
            let (reach, card) = app::profile::card(app, org, &self.mutual(org, id), self.now)?;
            Some((reach, card.map(route).boxed()))
        });
        let (close, escape) = (app::profile::Message::Close, app::profile::Message::Escape);
        anchor::beside(frame, card, route(close), route(escape))
    }

    /// The names of the other organizations here that someone is in as well,
    /// which only an email that both show can tell.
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

    /// Lay the open menu over the window. It can be that of an organization
    /// other than the one that is `open`.
    fn with_menu<'a>(
        &'a self,
        frame: Element<'a, Message>,
        open: &'a org::Org,
    ) -> Element<'a, Message> {
        let has_menu = |org: &&org::Org| org.app.as_ref().is_some_and(|it| it.context.is_open());
        let org = self.orgs.iter().find(has_menu).unwrap_or(open);
        let route = move |message| Message::Org {
            id: org.id,
            msg: org::Message::App(app::Message::Context(message)),
        };
        let groups = org.app.as_ref().and_then(|app| {
            let groups = app::context::groups(app, org, self.now)?.into_iter();
            let groups = groups.map(|group| {
                let items = group.into_iter();
                items.map(|item| item.map(route)).collect()
            });
            Some(groups.collect())
        });
        context::area(frame, groups, route(app::context::Message::Close))
    }

    /// The menu bar, on a system that has one.
    pub fn menu(&self) -> menu::Bar<Message> {
        menubar::view(menubar::Situation {
            theme: &self.appearance.choice,
            is_signed_in: matches!(self.screen, Screen::Main),
            organization: self.organization(),
        })
        .map(Message::Menu)
    }

    /// What the menus show of the organization in view.
    fn organization(&self) -> Option<menubar::Organization> {
        let is_signed_in = matches!(self.screen, Screen::Main);
        let org = self.orgs.get(self.here());
        let org = org.filter(|org| is_signed_in && org.self_user.is_some())?;
        let app = org.app.as_ref()?;
        Some(menubar::Organization {
            hides_muted: app.streams.hides_muted,
        })
    }

    /// Put the mark of a new version over a page without the bar of a person,
    /// which has it otherwise.
    fn with_update<'a>(&'a self, content: Element<'a, Message>) -> Element<'a, Message> {
        let mark = app::settings::updates::mark(&self.update);
        component::update::corner(mark.map(|it| it.map(Message::Update).boxed()), content)
    }

    /// Hear of what happens outside of the widgets.
    pub fn subscription(&self) -> Subscription<Message> {
        let url_sub = Subscription::batch([
            event::listen_url().map(|url| Message::UrlReceived(url.into())),
            device::mode_changes().map(device_mode),
            runtime::window::focus().map(Message::Focused),
            Subscription::batch([
                runtime::window::opened().map(placement::Message::Opened),
                runtime::window::settled().map(|()| placement::Message::Settled),
                runtime::window::closing().map(placement::Message::Closing),
            ])
            .map(Message::Placement),
            menu::settings_shortcut().map(|()| Message::Menu(menubar::Message::Settings)),
            shortcut::listen().map(Message::Shortcut),
            self.update.subscription().map(Message::Update),
        ]);

        match &self.screen {
            Screen::Auth(auth) => {
                Subscription::batch([auth.subscription().map(Message::Auth), url_sub])
            }
            Screen::Main => {
                // A message that is late says so.
                let apps = self.orgs.iter().filter_map(|org| org.app.as_ref());
                let is_sending = apps.into_iter().any(|app| app.chat.is_sending());
                let seconds = if is_sending { 2 } else { 60 };
                let ticks = time::every(Duration::from_secs(seconds)).map(|_| Message::Tick);
                Subscription::batch([ticks, url_sub])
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

/// Go to where the conversation in a pane is written.
fn write(pane: chat::Pane) -> Task<Message> {
    composer::focus(pane.text())
}

/// Forget the previews of all websites.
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

#[cfg(test)]
mod tests {
    mod about;
    mod channels;
    mod directs;
    mod embeds;
    mod galleries;
    mod harbor;
    mod hearings;
    mod integrations;
    mod mentions;
    mod menus;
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

    use super::*;
    use crate::app::{forum, gallery, settings, stream};
    use crate::fixture;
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
        Canard {
            screen: Screen::Main,
            orgs,
            active_org: 0,
            home: home::State::default(),
            switcher: None,
            is_listing: false,
            next_id: 10,
            now: fixture::NOW,
            is_focused: false,
            appearance: appearance::State::load(),
            visits: visit::Visits::load(),
            placement: placement::State::load(),
            notification: notification::State::start().0,
            update: update::State::start().0,
            update_item: menubar::UpdateItem::new().0,
            sought: None,
            trouble: None,
            gone: Vec::new(),
        }
    }

    fn app(message: app::Message) -> Message {
        Message::Org {
            id: org::Id(0),
            msg: org::Message::App(message),
        }
    }

    fn chat(message: chat::Message) -> Message {
        app(app::Message::Chat(message))
    }

    /// Press what `target` finds, and apply what that asks for.
    fn press(canard: &mut Canard, target: &'static str) {
        let mut ui = testing::view(canard.view(), WINDOW);
        ui.click(target).unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = canard.update(message);
        }
    }

    /// Choose `item` in the menu below the name of the organization.
    fn choose(canard: &mut Canard, item: &'static str) {
        let mut ui = testing::view(canard.view(), WINDOW);
        ui.click(testing::symbol("chevron_down")).unwrap();
        testing::settle(&mut ui);
        ui.click(item).unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        for message in messages {
            let _ = canard.update(message);
        }
    }

    fn settings(message: settings::Message) -> Message {
        app(app::Message::Settings(message))
    }

    fn shows(canard: &Canard, text: &'static str) -> bool {
        testing::view(canard.view(), WINDOW).find(text).is_ok()
    }

    /// Start the app again, with what is on disk.
    fn restart() -> Canard {
        Canard::new().0
    }

    /// Save an organization and its account, as if the app had run before.
    fn saved(org: &mut org::Org) {
        org.persist();
        session::add(org.account.clone()).unwrap();
    }

    fn place(canard: &Canard) -> Option<(i64, Option<String>)> {
        let place = canard.orgs[canard.active_org].app.as_ref()?.place()?;
        Some((place.stream_id()?, place.name().map(str::to_owned)))
    }

    /// What the server says of `org` when it connects.
    fn connected(org: &org::Org, streams: Vec<Stream>) -> Message {
        let mut initial = event_queue::Initial::default();
        initial.subscriptions = streams;
        initial.realm_users = org.users.clone();
        initial.realm_name = org.info.name.clone();
        initial.self_user_id = 1;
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

    /// Sign two people in, one after the other.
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
    fn an_account_that_is_not_saved_is_no_secret() {
        const UNSAVED: &str = "Couldn't save your account. You'll have to sign in again next time.";

        let mut canard = canard(Vec::new());
        // A folder in place of the file.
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

        // The next time that works, it is saved with the others.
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
        // A folder in place of the file.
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
        // Who signs in again is not forgotten.
        let _ = canard.sign_in(person("ada@harbor.example"));
        assert_eq!(emails().len(), 3);
    }

    #[test]
    fn nothing_is_kept_of_an_organization_that_was_left() {
        let mut org = fixture::org();
        saved(&mut org);
        let account = org.account.clone();
        let mut canard = canard(vec![org]);
        assert!(cache::load(&account).is_some());
        canard.sign_out(org::Id(0));
        assert!(cache::load(&account).is_none());
    }

    #[test]
    fn accounts_that_are_lost_at_the_start_are_missed() {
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
        // A muted channel is not at the top while the sidebar hides it.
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
        second.app = first.app;
        saved(&mut second);

        let mut canard = restart();
        assert_eq!(canard.active_org, 0);
        let post = stream::Message::SelectTopic {
            stream_id: fixture::FORUM,
            topic: "boats".into(),
        };
        let _ = canard.update(app(app::Message::Stream(post)));
        let _ = canard.update(Message::SelectOrg(1));
        let mut canard = restart();
        assert_eq!(canard.active_org, 1);
        let _ = canard.update(Message::SelectOrg(0));
        assert_eq!(
            place(&canard),
            Some((fixture::FORUM, Some("boats".to_owned())))
        );
        // It is still there when the server has said the same.
        let connected = connected(&canard.orgs[0], fixture::org().streams);
        let _ = canard.update(connected);
        assert_eq!(place(&canard).unwrap().0, fixture::FORUM);
        // The post is gone, as its list of topics shows.
        let topics = stream::Message::TopicsLoaded {
            stream_id: fixture::FORUM,
            topics: Ok(Vec::new()),
        };
        let _ = canard.update(app(app::Message::Stream(topics)));
        assert_eq!(place(&canard), Some((fixture::FORUM, None)));
    }

    #[test]
    fn a_channel_that_is_gone_makes_way_for_the_first_one() {
        let mut org = fixture::org();
        saved(&mut org);
        let select = |id| app(app::Message::Stream(stream::Message::Select(id)));
        let _ = restart().update(select(3));
        // Archived since then, as the kept file knows.
        org.streams[2].is_archived = true;
        org.persist();
        assert_eq!(place(&restart()), Some((1, None)));
        let _ = restart().update(select(3));

        // Gone since then, as only the server knows.
        org.streams[2].is_archived = false;
        org.persist();
        let mut canard = restart();
        assert_eq!(place(&canard), Some((3, None)));
        let mut left = org.streams.clone();
        left.remove(2);
        let connected_without = connected(&canard.orgs[0], left.clone());
        let _ = canard.update(connected_without);
        assert_eq!(place(&canard), Some((5, None)));

        // With no channel left, nothing is open.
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
        let select = |id| app(app::Message::Stream(stream::Message::Select(id)));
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
                .app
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
    fn the_settings_open_at_the_section_that_was_looked_at_last() {
        saved(&mut fixture::org());
        let mut canard = restart();
        press(&mut canard, testing::symbol("settings"));
        assert!(shows(&canard, "Organization"));
        let open = settings::Message::Select(settings::Section::Appearance);
        let _ = canard.update(settings(open));
        let _ = canard.update(settings(settings::Message::Close));
        let _ = canard.update(Message::Menu(menubar::Message::Settings));
        assert!(shows(&canard, "Dark Themes"));
        let mut canard = restart();
        press(&mut canard, testing::symbol("settings"));
        assert!(shows(&canard, "Dark Themes"));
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
        let _ = canard.update(app(app::Message::Stream(stream::Message::Select(3))));
        assert!(!shows(&canard, "Noor Haddad"), "it is so in every channel");
        let restarted = org::Org::new(org::Id(0), account);
        assert!(restarted.app.unwrap().members.is_hidden);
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
        // Going elsewhere clears the conversation.
        let _ = canard.update(app(app::Message::Stream(stream::Message::Select(3))));
        assert!(!lists(&canard));
        assert!(shows(&canard, "Noor Haddad"));
    }

    #[test]
    fn a_post_opens_beside_the_list_and_is_there_after_a_restart() {
        const TITLE: &str = "Spare propeller";

        let mut org = fixture::org();
        saved(&mut org);
        let mut canard = canard(vec![org]);
        let _ = canard.update(app(app::Message::Stream(stream::Message::Select(2))));
        assert!(shows(&canard, "Noor Haddad"));
        press(&mut canard, TITLE);
        assert!(shows(&canard, "Search or create a post..."));
        assert!(!shows(&canard, "Noor Haddad"));
        let spot = |canard: &Canard| canard.orgs[0].app.as_ref().unwrap().spot().unwrap();
        let there = chat::Spot {
            place: chat::Place::topic(2, TITLE),
            pane: chat::Pane::Beside,
        };
        assert_eq!(spot(&canard), there);

        // It goes in full from its menu, and is back beside the list from there.
        let mut ui = testing::view(canard.view(), WINDOW);
        ui.click(testing::symbol("ellipsis")).unwrap();
        testing::settle(&mut ui);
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
        org.app
            .as_mut()
            .unwrap()
            .streams
            .collapsed
            .toggle(stream::group::Key::Pinned);
        saved(&mut org);
        let mut canard = canard(vec![org]);
        // Only the sidebar, so that the cards and the header do not count.
        let listed = |canard: &Canard| {
            let org = &canard.orgs[0];
            let rows = app::sidebar(org.app.as_ref().unwrap(), org, fixture::NOW);
            testing::words(&mut testing::view(rows, (264.0, 1000.0)))
        };
        let count =
            |canard: &Canard, name: &str| listed(canard).iter().filter(|row| *row == name).count();
        let _ = canard.update(app(app::Message::Stream(stream::Message::Select(2))));
        let before = listed(&canard);
        let (joined, other, third) = (
            fixture::posts()[1].0.name.clone(),
            "Spare propeller",
            "Oars",
        );
        let open = |topic: &str| app(app::Message::Forum(forum::Message::Open(topic.into())));

        // One that is there already is not listed twice.
        let _ = canard.update(open(&joined));
        assert_eq!(listed(&canard), before);
        let _ = canard.update(open(third));
        assert_eq!(count(&canard, third), 1);
        let _ = canard.update(open(other));
        assert_eq!((count(&canard, third), count(&canard, other)), (0, 1));
        let restarted = restart();
        assert_eq!(count(&restarted, other), 1);

        // It is renamed while it is open.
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

        // A press on the row gives it the window, and closing takes it away.
        let select = stream::Message::SelectTopic {
            stream_id: fixture::FORUM,
            topic: "Two propellers".into(),
        };
        let _ = canard.update(app(app::Message::Stream(select)));
        let spot = canard.orgs[0].app.as_ref().unwrap().spot().unwrap();
        assert_eq!(spot.pane, chat::Pane::Main);
        let _ = canard.update(app(app::Message::Header(app::header::Message::Leave)));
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
        let known = &mut org.app.as_mut().unwrap().chat;
        for id in 0..60 {
            known.insert_message(canard_model::message::Message {
                stream_id: Some(fixture::OPEN),
                ..fixture::message(100 + id, 2, "", fixture::NOW, &format!("line {id}"))
            });
        }
        let mut canard = canard(vec![org]);
        let _ = canard.update(app(app::Message::Header(
            app::header::Message::ToggleMembers(window::Room::Beside),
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
        let _ = canard.update(app(app::Message::Header(app::header::Message::LeaveBeside)));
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
        assert!(restarted.app.unwrap().streams.hides_muted);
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
        // The open channel stays.
        assert!(shows(&canard, "announcements"));

        // Without groups there is no heading to open them by again.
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

        // What was on its way for the one that is gone reaches nobody.
        let _ = canard.update(app(app::Message::Settings(settings::Message::Open)));
        assert!(!shows(&canard, "Search settings"));
    }

    #[test]
    fn the_menu_bar_opens_the_settings_and_changes_the_theme() {
        let menu = |canard: &mut Canard, msg| {
            let _ = canard.update(Message::Menu(msg));
        };
        let mut canard = canard(vec![fixture::org()]);
        menu(&mut canard, menubar::Message::Settings);
        assert!(shows(&canard, "Appearance"));
        menu(
            &mut canard,
            menubar::Message::Theme(appearance::Choice::Fixed(appearance::Pick::BuiltIn(
                "ash".into(),
            ))),
        );
        assert_eq!(canard.theme().design().name, "ash");
        menu(&mut canard, menubar::Message::HideMuted(true));
        assert!(canard.orgs[0].app.as_ref().unwrap().streams.hides_muted);
        menu(&mut canard, menubar::Message::AddOrganization);
        assert!(matches!(canard.screen, Screen::Auth(_)));
        // Nothing is open that has settings.
        menu(&mut canard, menubar::Message::Settings);
        assert!(matches!(canard.screen, Screen::Auth(_)));
    }

    #[test]
    fn a_bad_answer_of_the_browser_is_told_while_waiting() {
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
        // The other one is open too, so it is saved along with it.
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
        let app = canard.orgs[0].app.as_ref().unwrap();
        let draft = app.chat.composer.draft(&place());
        assert_eq!(draft.text.text().trim(), "This one is not sent yet.");
        assert_eq!(draft.attachments.len(), 1);
        let letter = app.chat.outgoing(0).unwrap().letter.clone();
        assert_eq!(letter.content, "This one fails.");
        let failed = app::delivery::Failure {
            letter,
            error: fixture::lost(),
        };
        let _ = canard.update(chat(chat::Message::Sent {
            id: 0,
            result: Err(Box::new(failed)),
        }));
        assert!(shows(&canard, "Retry") && shows(&canard, "This one fails."));
    }

    /// How often pasting from the menu bar asks for a picture, once the field
    /// at a point was clicked.
    fn pictures_pasted_at(canard: &Canard, x: f32, y: f32) -> usize {
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::settle(&mut ui);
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
        // The form is in the middle of what is below the strip.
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
        press(&mut canard, "Appearance");
        assert!(shows(&canard, "Dark Themes"));
        let search = |text: &str| settings(settings::Message::Search(text.into()));
        let _ = canard.update(search("gradient"));
        assert!(shows(&canard, "Dark Themes"));
        assert!(!shows(&canard, "Same as Device"));
        assert!(!shows(&canard, "Account"));
        // The only section with a match opens.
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
        let select = stream::Message::SelectTopic {
            stream_id: fixture::OPEN,
            topic: "timetable".into(),
        };
        let _ = canard.update(app(app::Message::Stream(select)));
        assert!(shows(&canard, "Where does the winter table hang?"));
        assert!(!shows(&canard, "The north light is out again."));
        // The first is in the sidebar, the second in the header.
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
        // Nothing to write in that belongs to no post.
        let mut ui = testing::view(canard.view(), WINDOW);
        testing::click(&mut ui, 700.0, 1150.0);
        let _ = ui.typewrite("a");
        assert!(!ui.into_messages().any(|message| matches!(
            message,
            Message::Org {
                msg: org::Message::App(app::Message::Chat(chat::Message::Composer(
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
        let collapsed = &org.app.as_ref().unwrap().streams.collapsed;
        assert!(collapsed.contains(stream::group::Key::Pinned));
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
        let _ = canard.update(app(app::Message::Stream(stream::Message::SelectTopic {
            stream_id: fixture::FORUM,
            topic: TITLE.into(),
        })));
        assert_eq!(place(&canard), Some((fixture::FORUM, Some(TITLE.into()))));
        assert!(!shows(&canard, "New Post"));
        press(&mut canard, testing::symbol("arrow_left"));
        assert!(shows(&canard, "New Post"));
    }

    #[test]
    fn a_title_filters_the_posts_and_may_not_be_used_twice() {
        let mut canard = canard(vec![fixture::org()]);
        press(&mut canard, "boat repair");
        let title = |title: &str| app(app::Message::Forum(forum::Message::Title(title.into())));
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
        let app = org.app.as_mut().unwrap();
        let loaded = stream::Message::TopicsLoaded {
            stream_id: 3,
            topics: Ok(Vec::new()),
        };
        app.streams.update(loaded);
        let own = canard_model::message::Message {
            stream_id: Some(3),
            ..fixture::message(70, 1, "", fixture::NOW, "Good morning")
        };
        let _ = org.settle_channel();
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
        let app = canard.orgs[0].app.as_ref().unwrap();
        assert_eq!(app.streams.channel(), Some(fixture::FORUM));
        assert_eq!(app.chat.selected_topic, Some(topic));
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

    /// Have messages with pictures of all kinds. Returns what opens one.
    fn share_pictures(canard: &mut Canard) -> gallery::Message {
        let id = canard.orgs[0].id;
        let server = canard.orgs[0].account.server_url.clone();
        let path = |name: &str| {
            let link = format!("/user_uploads/2/{name}");
            canard_client::upload::Path::parse(&server, &link).unwrap()
        };
        let opened = canard.orgs[0].app.as_mut().unwrap();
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
            let _ = canard.update(app(app::Message::Gallery(message)));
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
        let _ = canard.update(app(app::Message::Forum(loaded)));
        gallery::Message::Open(path("pier.png"))
    }

    /// Time the emoji picker. Only a build that is optimized says much.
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

    /// Draws every screen at 1x and 2x, to look at:
    /// `PREVIEW=/some/folder THEME=dark cargo test previews -- --ignored`.
    #[test]
    #[ignore = "writes pictures for a person to look at"]
    fn previews() {
        let folder = std::path::PathBuf::from(std::env::var_os("PREVIEW").unwrap());
        // Draw fewer to look at one thing.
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
        let open = settings::Message::Select(settings::Section::Appearance);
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
        let _ = main.update(settings(settings::Message::Stay));
        let _ = main.update(app(app::Message::Stream(stream::Message::Select(2))));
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
            let _ = main.update(app(app::Message::Forum(loaded)));
        }
        save("forum", &main, WINDOW, Some((700.0, 220.0)));
        save("forum-narrow", &main, narrow, None);
        for message in [
            forum::Message::Title("Oars".into()),
            forum::Message::Compose,
        ] {
            let _ = main.update(app(app::Message::Forum(message)));
        }
        save("forum-new", &main, WINDOW, None);
        let _ = main.update(app(app::Message::Stream(stream::Message::Select(3))));
        save("loading", &main, WINDOW, None);
        main.orgs[0].app = Some(app::App::new("https://harbor.example"));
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
        let _ = headed.update(app(app::Message::Stream(stream::Message::SelectTopic {
            stream_id: fixture::OPEN,
            topic: "night shift".into(),
        })));
        press(&mut headed, testing::symbol("users"));
        save("header-topic", &headed, WINDOW, None);
        let over = app::header::Message::ToggleMembers(window::Room::Over);
        let _ = headed.update(app(app::Message::Header(over)));
        save("header-members-over", &headed, (720.0, 700.0), None);

        menus::previews(&folder, only.as_deref(), canard(vec![fixture::org()]));

        let mut beside = canard(vec![fixture::org()]);
        let open = || chat::Message::SelectTopic("night shift".into());
        let _ = beside.update(chat(open()));
        save("beside-chat", &beside, WINDOW, None);
        save("beside-narrow", &beside, (900.0, 700.0), None);
        let _ = beside.update(app(app::Message::Stream(stream::Message::Select(2))));
        for (topic, first) in fixture::posts() {
            let first = canard_model::message::Message {
                stream_id: Some(2),
                topic: topic.name,
                ..first
            };
            let app = beside.orgs[0].app.as_mut().unwrap();
            app.chat.insert_message(first);
        }
        let post = fixture::posts()[1].0.name.clone();
        let _ = beside.update(app(app::Message::Forum(app::forum::Message::Open(post))));
        save("beside", &beside, (1440.0, 900.0), None);

        let mut shared = canard(vec![fixture::org()]);
        let open = share_pictures(&mut shared);
        save("pictures", &shared, WINDOW, None);
        save("pictures-narrow", &shared, narrow, None);
        let _ = shared.update(app(app::Message::Gallery(open)));
        save("picture-open", &shared, WINDOW, None);
        let _ = shared.update(app(app::Message::Gallery(gallery::Message::Close)));
        let _ = shared.update(app(app::Message::Stream(stream::Message::Select(2))));
        save("pictures-forum", &shared, WINDOW, None);
    }
}
