//! What is being written, in each place: the text, the pictures and the message
//! it answers. In an unrolled channel, that is one of its topics at a time.

mod attachment;
mod choice;
mod draft;
mod edit;
mod edits;
pub mod unsent;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use canard_client::Client;
use canard_client::error::Error;
use canard_model::people::People;
use ui::component::composer::Binding;
use ui::component::{Tone, composer, context, destination, reply};
use ui::content::{image, text_editor};
use ui::runtime::keyboard::key::Named;
use ui::runtime::keyboard::{self, Modifiers};
use ui::runtime::{Task, clipboard};
use ui::{Action, Element, component};

use self::attachment::{Attachment, Pixels, Upload};
use self::edit::Edit;
use self::edits::Edits;
use self::unsent::{Changed, Written};
use super::open::Open;
use super::place::{Pane, Place};
use crate::app::context::Target;
use crate::app::delivery::To;
use crate::app::relocation::{Relocation, Topic};
use crate::app::stream;

pub use attachment::Uploaded;
pub use draft::{Draft, Reply};

/// What happens where a message is written.
#[derive(Debug, Clone)]
pub enum Message {
    /// The text was edited, or its caret or selection moved.
    Typed(text_editor::Action),
    /// Send what is written in this place to it.
    Submit(Place),
    /// Choose a topic for what is written.
    ChooseTopic,
    /// What to find a topic by changed.
    FindTopic(String),
    /// The keyboard went to this topic, at a position of the list.
    ReachTopic { topic: String, position: usize },
    /// Write to this topic.
    TopicChosen(String),
    /// Leave the topic as it was.
    CancelChoice,
    /// Read a picture from the clipboard. Text is pasted alongside.
    PasteImage,
    /// A picture was read from the clipboard for the draft of a place.
    ImagePasted {
        place: Place,
        image: clipboard::Image,
    },
    /// The picture with this id was uploaded, or not.
    UploadCompleted {
        id: u64,
        result: Result<Uploaded, attachment::Error>,
    },
    /// Take a picture out again.
    RemoveAttachment(u64),
    /// Do not answer the message after all.
    CancelReply,
    /// Follow this link to the message that is answered.
    ShowAnswered(String),
    /// Leave the thread that is open beside its channel.
    Leave,
    /// Do something with the text of a place.
    Command { place: Place, command: Command },
    /// Text was read from the clipboard for a place.
    TextPasted { place: Place, text: Arc<String> },
    /// Give the message that is edited its new words.
    SaveEdit,
    /// The message with this id has them, or not.
    EditSaved {
        number: u64,
        result: Result<(), Error>,
    },
    /// Leave the message as it is.
    CancelEdit,
    /// Edit the last message of one's own in this place.
    EditLast,
    /// Open a menu.
    Context(Target),
}

impl Message {
    /// Whether it changes what is written.
    pub fn is_edit(&self) -> bool {
        match self {
            Self::Typed(action) => action.is_edit(),
            Self::TextPasted { .. } => true,
            _ => false,
        }
    }
}

/// What the menu of the text offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// What the parent has to do.
pub enum Instruction {
    /// Send this. It left the composer.
    Send { draft: Draft, to: To },
    /// Take what is written to this topic.
    Aim(String),
    /// Close the thread beside the channel.
    Leave,
    /// Go where this link leads.
    Follow(String),
    /// Show this picture without downloading it again.
    Uploaded(Uploaded),
    /// Edit the last message of one's own in the open place.
    EditLast,
    /// Open a menu.
    Context(Target),
}

/// What is being written, in every place.
#[derive(Default)]
pub struct State {
    drafts: HashMap<Place, Draft>,
    /// The messages that are edited. Each hides the draft of its place.
    edits: Edits,
    /// Where an edit just ended, and when Enter was last pressed there.
    ended: Option<(Place, Instant)>,
    /// Stands in for the draft of a place where nothing was written.
    blank: Draft,
    /// What is done to find a topic, while one is being chosen.
    search: Option<choice::Search>,
    /// How many edits were begun.
    edits_begun: u64,
    /// The id of the next picture.
    next_id: u64,
}

impl State {
    /// What is being written in a place.
    pub fn draft(&self, place: &Place) -> &Draft {
        self.drafts.get(place).unwrap_or(&self.blank)
    }

    fn draft_mut(&mut self, place: Place) -> &mut Draft {
        self.drafts.entry(place).or_default()
    }

    /// Whether a picture or the new words of a message are on their way.
    pub fn is_sending(&self) -> bool {
        let mut attachments = self.drafts.values().flat_map(|draft| &draft.attachments);
        attachments.any(Attachment::is_uploading)
            || self.edits.iter().any(|(_, edit)| edit.is_saving())
    }

    /// The drafts of all places.
    pub fn written(&self) -> impl Iterator<Item = Written> {
        let drafts = self.drafts.iter().filter(|(_, draft)| !draft.is_empty());
        drafts.map(|(place, draft)| Written::new(place, draft))
    }

    /// The messages that are being given new words.
    pub fn changed(&self) -> impl Iterator<Item = Changed> {
        let edits = self.edits.iter().filter(|(_, edit)| !edit.is_settled());
        edits.map(|(place, edit)| Changed::new(place, edit))
    }

    /// Go on with what was written before the app started again.
    pub fn take_up(&mut self, written: Vec<Written>, changed: Vec<Changed>) {
        for written in written {
            let place = written.place.clone();
            let draft = written.into_draft(&mut self.next_id);
            self.draft_mut(place).absorb(draft);
        }
        for changed in changed {
            self.edits_begun += 1;
            let place = changed.place.clone();
            self.edits.add(place, changed.into_edit(self.edits_begun));
        }
    }

    /// The topics that something is being written for.
    pub fn topics(&self) -> impl Iterator<Item = &Topic> {
        let drafts = self.drafts.iter().filter(|(_, draft)| !draft.is_empty());
        let places = drafts.map(|(place, _)| place).chain(self.edits.places());
        places.filter_map(Place::as_topic)
    }

    /// The direct conversations that something is being written in.
    pub fn people(&self) -> impl Iterator<Item = &People> {
        let drafts = self.drafts.iter().filter(|(_, draft)| !draft.is_empty());
        drafts.filter_map(|(place, _)| match place {
            Place::Direct(people) => Some(people),
            Place::Channel(_) | Place::Topic(_) => None,
        })
    }

    /// What cancels the edit, the choice of a topic or the answer in a place,
    /// whichever is on top.
    pub fn cancel(&self, place: &Place) -> Option<Message> {
        if self.is_editing(place) {
            Some(Message::CancelEdit)
        } else if self.search.is_some() {
            Some(Message::CancelChoice)
        } else {
            let answer = self.draft(place).reply.as_ref();
            answer.map(|_| Message::CancelReply)
        }
    }

    /// Whether a message is edited in a place.
    pub fn is_editing(&self, place: &Place) -> bool {
        self.edits.get(place).is_some()
    }

    /// The message that a reply is being written to in a place, if the box
    /// there shows that.
    pub fn answered(&self, place: &Place) -> Option<i64> {
        let reply = self.draft(place).reply.as_ref();
        let reply = reply.filter(|_| !self.is_editing(place));
        reply.map(|reply| reply.message_id)
    }

    /// The text that is in sight in a place.
    pub fn text(&self, place: &Place) -> &text_editor::Content {
        match self.edits.get(place) {
            Some(edit) => &edit.text,
            None => &self.draft(place).text,
        }
    }

    /// Bring the draft of a place back after an edit. Another Enter right
    /// after that was meant for the edit.
    fn end_edit(&mut self, number: u64) {
        let place = self.edits.end(number);
        self.ended = place.map(|place| (place, Instant::now()));
    }

    /// Whether Enter was pressed as part of ending an edit.
    fn is_ending(&mut self, place: &Place) -> bool {
        /// The longest time between two presses that belong together.
        const PAUSE: Duration = Duration::from_millis(500);

        let ended = self.ended.as_mut().filter(|(at, _)| at == place);
        let Some((_, last)) = ended.filter(|(_, last)| last.elapsed() < PAUSE) else {
            return false;
        };
        *last = Instant::now();
        true
    }

    /// Change the text that is in sight in a place.
    fn perform(&mut self, place: Place, action: text_editor::Action) {
        self.ended = None;
        match self.edits.get_mut(&place) {
            Some(edit) => edit.perform(action),
            None => self.draft_mut(place).text.perform(action),
        }
    }

    /// Take in a message for the draft of the place that is `open` in a pane.
    pub fn update(
        &mut self,
        message: Message,
        client: Option<&Client>,
        open: Option<Place>,
        pane: Pane,
    ) -> Action<Instruction, Message> {
        // Pictures arrive whatever is open.
        let message = match message {
            Message::ImagePasted { place, image } => {
                return Action::task(self.attach(place, image, client));
            }
            Message::UploadCompleted { id, result } => {
                let mut attachments = self
                    .drafts
                    .values_mut()
                    .flat_map(|draft| &mut draft.attachments);
                if let Some(attachment) = attachments.find(|it| it.id == id) {
                    return match result {
                        Ok(uploaded) => {
                            attachment.state = Upload::Ready {
                                url: uploaded.url.clone(),
                            };
                            Action::instruction(Instruction::Uploaded(uploaded))
                        }
                        Err(error) => {
                            attachment.state = Upload::Failed { error };
                            Action::none()
                        }
                    };
                }
                return Action::none();
            }
            Message::TextPasted { place, text } => {
                let paste = text_editor::Edit::Paste(text);
                self.perform(place, text_editor::Action::Edit(paste));
                return Action::none();
            }
            Message::EditSaved { number, result } => {
                let mut edits = self.edits.iter_mut();
                let Some((_, edit)) = edits.find(|(_, edit)| edit.number == number) else {
                    return Action::none();
                };
                let is_done = match result {
                    Ok(()) => edit.settle(),
                    Err(error) => {
                        tracing::warn!("Failed to edit a message: {error}");
                        edit.fail(&error);
                        false
                    }
                };
                drop(edits);
                if is_done {
                    self.end_edit(number);
                }
                return Action::none();
            }
            message => message,
        };

        let Some(place) = open else {
            return Action::none();
        };
        // What is open can have changed since it was drawn.
        if let Message::Submit(meant) | Message::Command { place: meant, .. } = &message
            && *meant != place
        {
            return Action::none();
        }
        match message {
            Message::Typed(action) => {
                self.perform(place, action);
                Action::none()
            }
            Message::Command { command, .. } => Action::task(Task::batch([
                self.command(place, command),
                composer::focus(pane.text()),
            ])),
            Message::SaveEdit => {
                let Some(edit) = self.edits.get_mut(&place) else {
                    return Action::none();
                };
                let number = edit.number;
                if edit.is_settled() {
                    self.end_edit(number);
                    return Action::none();
                }
                let Some(client) = client.filter(|_| edit.is_ready()) else {
                    return Action::none();
                };
                let saved = edit.save(client);
                Action::task(saved.map(move |result| Message::EditSaved { number, result }))
            }
            Message::CancelEdit => {
                self.edits.remove(&place);
                Action::none()
            }
            Message::Context(target) => Action::instruction(Instruction::Context(target)),
            Message::Submit(_) if self.is_ending(&place) => Action::none(),
            Message::Submit(_) => {
                // It never goes anywhere but where it was written.
                let Some(to) = place.address() else {
                    return Action::none();
                };
                let draft = self.draft_mut(place);
                // Without a client the draft stays, to be sent once the
                // connection is back.
                if client.is_none() || !draft.is_ready() {
                    return Action::none();
                }
                let draft = draft.take();
                Action::instruction(Instruction::Send { draft, to })
            }
            Message::ChooseTopic => {
                self.search = Some(choice::Search::default());
                Action::task(destination::focus(choice::FIELD))
            }
            Message::FindTopic(query) => {
                self.search = Some(choice::Search::new(query));
                Action::task(destination::reveal(0))
            }
            Message::ReachTopic { topic, position } => {
                if let Some(search) = &mut self.search {
                    search.reached = Some(topic);
                }
                Action::task(destination::reveal(position))
            }
            Message::TopicChosen(topic) => {
                self.search = None;
                Action::task(composer::focus(pane.text())).with_instruction(Instruction::Aim(topic))
            }
            Message::CancelChoice => {
                self.search = None;
                Action::task(composer::focus(pane.text()))
            }
            Message::PasteImage => Action::task(paste_image(place)),
            Message::RemoveAttachment(id) => {
                self.draft_mut(place).attachments.retain(|it| it.id != id);
                Action::none()
            }
            Message::CancelReply => {
                self.draft_mut(place).reply = None;
                Action::none()
            }
            Message::ShowAnswered(link) => {
                // The writing goes on.
                let focus = composer::focus(pane.text());
                Action::task(focus).with_instruction(Instruction::Follow(link))
            }
            Message::Leave => Action::instruction(Instruction::Leave),
            Message::EditLast => Action::instruction(Instruction::EditLast),
            Message::ImagePasted { .. }
            | Message::UploadCompleted { .. }
            | Message::TextPasted { .. }
            | Message::EditSaved { .. } => Action::none(),
        }
    }

    /// Do what the menu of the text says.
    fn command(&mut self, place: Place, command: Command) -> Task<Message> {
        let selection = self.text(&place).selection();
        match command {
            Command::Copy | Command::Cut => {
                let Some(selection) = selection else {
                    return Task::none();
                };
                if command == Command::Cut {
                    let delete = text_editor::Action::Edit(text_editor::Edit::Delete);
                    self.perform(place, delete);
                }
                clipboard::write(selection).discard()
            }
            Command::Paste => {
                // An edited message has no pictures of its own.
                let image = if self.is_editing(&place) {
                    Task::none()
                } else {
                    paste_image(place.clone())
                };
                let text = clipboard::read_text().then(move |result| match result {
                    Ok(text) => Task::done(Message::TextPasted {
                        place: place.clone(),
                        text,
                    }),
                    Err(_) => Task::none(),
                });
                Task::batch([text, image])
            }
            Command::SelectAll => {
                self.perform(place, text_editor::Action::SelectAll);
                Task::none()
            }
        }
    }

    /// Put words where the caret is, apart from those before it.
    pub fn insert(&mut self, place: Place, words: &str, pane: Pane) -> Task<Message> {
        let content = self.text(&place);
        let caret = content.cursor().position;
        let line = content.line(caret.line).map(|line| line.text.into_owned());
        let before = line.and_then(|line| line.get(..caret.index)?.chars().next_back());
        let space = before.is_some_and(|before| !before.is_whitespace());
        let words = format!("{}{words} ", if space { " " } else { "" });
        let paste = text_editor::Edit::Paste(Arc::new(words));
        self.perform(place, text_editor::Action::Edit(paste));
        composer::focus(pane.text())
    }

    /// Whether an edit makes way for something else. One with new words does
    /// not, and says so.
    fn makes_way(&mut self, place: &Place) -> bool {
        match self.edits.get_mut(place) {
            Some(edit) if !edit.is_settled() => {
                edit.block();
                false
            }
            _ => true,
        }
    }

    /// End the edit in a place, unless that has new words. Returns whether
    /// there is none any more.
    pub fn make_way(&mut self, place: &Place) -> bool {
        let is_free = self.makes_way(place);
        if is_free {
            self.edits.remove(place);
        }
        is_free
    }

    /// Take the draft of a place to another one, below what is written there.
    pub fn carry(&mut self, from: &Place, to: Place) {
        if *from != to
            && let Some(draft) = self.drafts.remove(from)
        {
            self.draft_mut(to).absorb(draft);
        }
    }

    /// Leave the choice of a topic.
    pub fn stop_choosing(&mut self) {
        self.search = None;
    }

    /// Start editing a message that says `content`, unless another edit is
    /// not finished.
    pub fn edit(&mut self, place: Place, id: i64, content: String, pane: Pane) -> Task<Message> {
        let is_open = self.edits.get(&place).is_some_and(|edit| edit.id == id);
        if !is_open && self.makes_way(&place) {
            self.edits.remove(&place);
            self.edits_begun += 1;
            let edit = Edit::new(self.edits_begun, id, content);
            self.edits.show(place, edit);
        }
        composer::focus(pane.text())
    }

    /// Start answering a message, in place of editing one that has no new
    /// words.
    pub fn answer(&mut self, place: Place, reply: Reply, pane: Pane) -> Task<Message> {
        if self.makes_way(&place) {
            self.edits.remove(&place);
            self.draft_mut(place).reply = Some(reply);
        }
        composer::focus(pane.text())
    }

    /// Put a draft back that was not sent. It takes the place of what is
    /// there, which must be empty: two drafts can answer different messages.
    pub fn restore(&mut self, place: Place, sent: Draft, pane: Pane) -> Task<Message> {
        self.drafts.insert(place, sent);
        composer::focus(pane.text())
    }

    /// These messages were deleted, and can't be answered or edited any more.
    pub fn forget(&mut self, ids: &[i64]) {
        let gone = self.edits.iter_mut();
        let gone = gone.filter(|(_, edit)| ids.contains(&edit.id));
        let mut unchanged = Vec::new();
        for (_, edit) in gone {
            if edit.is_unchanged() {
                unchanged.push(edit.number);
            } else {
                edit.lose();
            }
        }
        for number in unchanged {
            self.end_edit(number);
        }
        for draft in self.drafts.values_mut() {
            let answers = |reply: &Reply| ids.contains(&reply.message_id);
            draft.reply.take_if(|reply| answers(reply));
        }
    }

    /// Follow threads to where they are now. What is written for one that went
    /// out of reach stays, for a thread with its old name. What is written in
    /// a channel's own chat stays there, wherever its messages go. What was in
    /// sight in an `open` place stays so.
    pub fn relocate(&mut self, moves: &[Relocation], open: &[Place]) {
        for draft in self.drafts.values_mut() {
            draft.relocate(moves);
        }
        // All are taken out first, as one can come to where another was.
        let whole = moves.iter().filter(|it| it.brings_along());
        let taken: Vec<_> = whole
            .map(|relocation| {
                let old = Place::Topic(relocation.from.clone());
                let new = Place::Topic(relocation.to.clone());
                let is_open = open.contains(&old);
                let (edits, draft) = (self.edits.take(&old), self.drafts.remove(&old));
                (new, is_open, edits, draft)
            })
            .collect();
        for (new, is_open, edits, draft) in taken {
            if is_open {
                // What is typed next must not end up in another edit there.
                for edit in edits.into_iter().rev() {
                    self.edits.show(new.clone(), edit);
                }
            } else {
                for edit in edits {
                    self.edits.add(new.clone(), edit);
                }
            }
            if let Some(draft) = draft {
                self.draft_mut(new).absorb(draft);
            }
        }
    }

    /// Add a picture to the draft of a place, and upload it.
    fn attach(
        &mut self,
        place: Place,
        pasted: clipboard::Image,
        client: Option<&Client>,
    ) -> Task<Message> {
        let id = self.next_id;
        self.next_id += 1;
        let filename = format!("paste-{id}.png");
        let clipboard::Image { size, rgba, .. } = pasted;
        let pixels = Pixels {
            rgba: rgba.to_vec(),
            width: size.width,
            height: size.height,
        };
        let (state, task) = match client {
            Some(client) => {
                let upload = attachment::upload(client.clone(), filename.clone(), pixels);
                let task = Task::perform(upload, move |result| Message::UploadCompleted {
                    id,
                    result,
                });
                (Upload::Uploading, task)
            }
            None => {
                let error = attachment::Error::Disconnected;
                (Upload::Failed { error }, Task::none())
            }
        };
        self.draft_mut(place).attachments.push(Attachment {
            id,
            filename,
            // Built once: each clone shares its id, so the renderer keeps its
            // texture.
            handle: image::Handle::from_rgba(size.width, size.height, rgba),
            state,
        });
        task
    }
}

/// The box to write in at a `place` of what is `open` in a pane. It says which
/// topic that is and offers others if the channel is `unrolled`. That of a
/// direct conversation names its organization if there are `several`. The one
/// who is answered has a name in this `tone`.
pub fn view<'a>(
    state: &'a State,
    pane: Pane,
    open: Open<'a>,
    place: Place,
    unrolled: bool,
    several: bool,
    tone: impl Fn(&Reply) -> Tone,
) -> Element<'a, Message> {
    let with_menu = |composer: Element<'a, Message>| -> Element<'a, Message> {
        context::target(composer, Message::Context(Target::Text(pane))).into()
    };
    if let Some(edit) = state.edits.get(&place) {
        return with_menu(editing(edit, pane));
    }
    let draft = state.draft(&place);
    let placeholder = match open {
        Open::Channel(open) if unrolled => match place.name() {
            Some(topic) => {
                let topic = stream::topic_name(topic);
                format!("Message #{} > {topic}", open.stream.name)
            }
            None => format!("Message #{}", open.stream.name),
        },
        Open::Channel(open) => match open.thread(&place) {
            Some(thread) => format!("Message \"{thread}\""),
            None => format!("Message #{}", open.stream.name),
        },
        Open::Direct(open) => format!("Message {}", open.address(several)),
    };
    let destination = open.channel().filter(|_| unrolled).map(|open| {
        let topic = place.name().map(|it| stream::topic_name(it).to_owned());
        let search = state.search.as_ref();
        let choice = search.map(|search| choice::view(open, search, place.name()));
        destination(topic, Message::ChooseTopic, Message::CancelChoice).choice(choice)
    });
    let submit = if unrolled && place.name().is_none() {
        Message::ChooseTopic
    } else {
        Message::Submit(place)
    };
    let submit = draft.is_ready().then_some(submit);

    let on_escape = match pane {
        _ if draft.reply.is_some() => Binding::Custom(Message::CancelReply),
        Pane::Main => Binding::Unfocus,
        Pane::Beside => Binding::Custom(Message::Leave),
    };

    let is_empty = draft.is_empty() && draft.text.line_count() == 1;

    let editor = composer(pane.text(), &draft.text)
        .placeholder(placeholder)
        .on_action(Message::Typed)
        .key_binding(move |key_press| {
            if leads_away(&key_press) {
                return None;
            }
            let modifiers = key_press.modifiers;
            // Every key comes by, also those that are for something else.
            if is_empty
                && key_press.is_focused
                && modifiers.is_empty()
                && key_press.key == keyboard::Key::Named(Named::ArrowUp)
            {
                return Some(Binding::Custom(Message::EditLast));
            }
            match Binding::from_key_press(key_press) {
                // Enter does nothing while there is nothing to send, or an
                // upload is still running.
                Some(Binding::Enter) if !modifiers.shift() => submit.clone().map(Binding::Custom),
                Some(Binding::Unfocus) => Some(on_escape.clone()),
                other => other,
            }
        })
        .on_paste(Message::PasteImage)
        .destination(destination)
        .attachments(
            draft
                .attachments
                .iter()
                .map(|attachment| preview(attachment, pane))
                .collect(),
        );
    let editor = match &draft.reply {
        Some(answered) => {
            let link = answered.link.clone().map(Message::ShowAnswered);
            let bar = reply::draft(&answered.sender, tone(answered), Message::CancelReply);
            editor.reply(bar.on_press(link))
        }
        None => editor,
    };
    with_menu(editor.into())
}

/// The box while a message is edited in it.
fn editing(edit: &Edit, pane: Pane) -> Element<'_, Message> {
    composer(pane.text(), &edit.text)
        .placeholder("Edit message")
        .on_action(Message::Typed)
        .key_binding(|key_press| {
            if leads_away(&key_press) {
                return None;
            }
            let modifiers = key_press.modifiers;
            match Binding::from_key_press(key_press) {
                Some(Binding::Enter) if !modifiers.shift() => {
                    Some(Binding::Custom(Message::SaveEdit))
                }
                Some(Binding::Unfocus) => Some(Binding::Custom(Message::CancelEdit)),
                other => other,
            }
        })
        .reply(reply::editing(Message::CancelEdit))
        .error(edit.error())
        .into()
}

/// Whether a key goes to another place, and does not move the caret.
fn leads_away(key_press: &text_editor::KeyPress) -> bool {
    let is_arrow = matches!(
        key_press.key,
        keyboard::Key::Named(Named::ArrowUp | Named::ArrowDown)
    );
    is_arrow && key_press.modifiers - Modifiers::SHIFT == Modifiers::ALT
}

/// Read a picture from the clipboard, if one is there.
fn paste_image(place: Place) -> Task<Message> {
    clipboard::read_image().then(move |result| match result {
        Ok(image) => Task::done(Message::ImagePasted {
            place: place.clone(),
            image,
        }),
        Err(_) => Task::none(),
    })
}

fn preview(attachment: &Attachment, pane: Pane) -> Element<'_, Message> {
    let progress = match &attachment.state {
        Upload::Uploading => component::attachment::State::Uploading,
        Upload::Ready { .. } => component::attachment::State::Ready,
        Upload::Failed { error } => component::attachment::State::Failed(error.to_string().into()),
    };
    let preview = component::attachment::attachment(
        &attachment.handle,
        &attachment.filename,
        progress,
        Message::RemoveAttachment(attachment.id),
    );
    let target = Target::Attachment {
        id: attachment.id,
        pane,
    };
    context::target(preview, Message::Context(target)).into()
}
