//! The composer of each place: its text, its pictures and the message it
//! replies to. An unrolled channel writes to one of its topics at a time.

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
use canard_model::topic::Name;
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
use super::Settings;
use super::open::Open;
use super::place::{Pane, Place};
use crate::org::Org;
use crate::panes::context::Target;
use crate::panes::delivery::To;
use crate::panes::gallery;
use crate::panes::relocation::{Relocation, Topic};

pub use attachment::Uploaded;
pub use draft::{Draft, Reply};

/// The messages of the composer.
#[derive(Debug, Clone)]
pub enum Message {
    /// Focus the editor after a click on the compact sender prompt.
    Focus,
    /// The text was edited, or its caret or selection moved.
    Typed(text_editor::Action),
    /// Send the draft of this place.
    Submit(Place),
    /// Open the list of topics to choose where the message goes.
    ChooseTopic,
    /// The text in the topic search field changed.
    FindTopic(String),
    /// A topic in the list was reached with the arrow keys, at this position.
    ReachTopic { topic: Name, position: usize },
    /// Write to this topic.
    TopicChosen(Name),
    /// Close the list of topics without a change.
    CancelChoice,
    /// Paste a picture from the clipboard. The editor pastes text itself.
    PasteImage,
    /// A picture was read from the clipboard for the draft of a place.
    ImagePasted {
        place: Place,
        image: clipboard::Image,
    },
    /// The picture with this id was uploaded, or that failed.
    UploadCompleted {
        id: u64,
        result: Result<Uploaded, attachment::Error>,
    },
    /// Enlarge a picture from the current draft.
    PreviewAttachment(u64),
    /// Remove a picture from the draft.
    RemoveAttachment(u64),
    /// Remove the reply from the draft.
    CancelReply,
    /// Follow this link to the message being replied to.
    ShowAnswered(String),
    /// Close the thread that is open beside its channel.
    Leave,
    /// Run a command of the context menu on the text of a place.
    Command { place: Place, command: Command },
    /// Text was read from the clipboard for a place.
    TextPasted { place: Place, text: Arc<String> },
    /// Save the edit of a message.
    SaveEdit,
    /// The edit with this number was saved, or that failed.
    EditSaved {
        number: u64,
        result: Result<(), Error>,
    },
    /// Cancel the edit of a message.
    CancelEdit,
    /// Edit the signed-in user's last message in this place.
    EditLast,
    /// Open a context menu.
    Context(Target),
}

impl Message {
    /// Whether the message changes the text.
    pub fn is_edit(&self) -> bool {
        match self {
            Self::Typed(action) => action.is_edit(),
            Self::TextPasted { .. } => true,
            _ => false,
        }
    }
}

/// What the parent has to do.
pub enum Instruction {
    /// Send this draft. It is no longer in the composer.
    Send { draft: Draft, to: To },
    /// Choose this topic for new messages.
    Choose(Name),
    /// Close the thread beside the channel.
    Leave,
    /// Open this link.
    Follow(String),
    /// Show this picture without downloading it again.
    Uploaded(Uploaded),
    /// Show the draft's pictures in the gallery.
    Pictures(gallery::Message),
    /// Edit the signed-in user's last message in the open place.
    EditLast,
    /// Open a context menu.
    Context(Target),
}

/// The drafts and edits of every place.
#[derive(Default)]
pub struct State {
    drafts: HashMap<Place, Draft>,
    /// The messages being edited. An edit hides the draft of its place.
    edits: Edits,
    /// Where an edit just ended, and when Enter was last pressed there.
    ended: Option<(Place, Instant)>,
    /// The empty draft, for places without one.
    blank: Draft,
    /// The topic search, while the list of topics is open.
    search: Option<choice::Search>,
    /// The number of the last edit.
    edits_begun: u64,
    /// The id of the next picture.
    next_id: u64,
}

impl State {
    /// The draft of a place.
    pub fn draft(&self, place: &Place) -> &Draft {
        self.drafts.get(place).unwrap_or(&self.blank)
    }

    fn draft_mut(&mut self, place: Place) -> &mut Draft {
        self.drafts.entry(place).or_default()
    }

    /// Whether a picture is uploading or an edit is being saved.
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

    /// The unfinished edits.
    pub fn changed(&self) -> impl Iterator<Item = Changed> {
        let edits = self.edits.iter().filter(|(_, edit)| !edit.is_finished());
        edits.map(|(place, edit)| Changed::new(place, edit))
    }

    /// Restore the drafts and edits from before the app restarted.
    pub fn restore(&mut self, written: Vec<Written>, changed: Vec<Changed>) {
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

    /// The topics that have a draft or an edit.
    pub fn topics(&self) -> impl Iterator<Item = &Topic> {
        let drafts = self.drafts.iter().filter(|(_, draft)| !draft.is_empty());
        let places = drafts.map(|(place, _)| place).chain(self.edits.places());
        places.filter_map(Place::as_topic)
    }

    /// The direct conversations that have a draft.
    pub fn people(&self) -> impl Iterator<Item = &People> {
        let drafts = self.drafts.iter().filter(|(_, draft)| !draft.is_empty());
        drafts.filter_map(|(place, _)| match place {
            Place::Direct(people) => Some(people),
            Place::Channel(_) | Place::Topic(_) => None,
        })
    }

    /// The message that Escape sends in a place: it cancels the edit, the
    /// choice of a topic or the reply, in that order.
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

    /// Whether a message is being edited in a place.
    pub fn is_editing(&self, place: &Place) -> bool {
        self.edits.get(place).is_some()
    }

    /// The message that the draft of a place replies to, if the composer shows
    /// that.
    pub fn answered(&self, place: &Place) -> Option<i64> {
        let reply = self.draft(place).reply.as_ref();
        let reply = reply.filter(|_| !self.is_editing(place));
        reply.map(|reply| reply.message_id)
    }

    /// The text that the composer shows for a place: the edit, or else the
    /// draft.
    pub fn text(&self, place: &Place) -> &text_editor::Content {
        match self.edits.get(place) {
            Some(edit) => &edit.text,
            None => &self.draft(place).text,
        }
    }

    /// End an edit, so that the composer shows the draft again. Another Enter
    /// right after that was meant for the edit and must not send the draft.
    fn end_edit(&mut self, number: u64) {
        let place = self.edits.end(number);
        self.ended = place.map(|place| (place, Instant::now()));
    }

    /// Whether this Enter still belongs to the edit that just ended.
    fn is_ending(&mut self, place: &Place) -> bool {
        /// The longest time between two presses of Enter that belong together.
        const PAUSE: Duration = Duration::from_millis(500);

        let ended = self.ended.as_mut().filter(|(at, _)| at == place);
        let Some((_, last)) = ended.filter(|(_, last)| last.elapsed() < PAUSE) else {
            return false;
        };
        *last = Instant::now();
        true
    }

    /// Apply an action to the text that the composer shows for a place.
    fn perform(&mut self, place: Place, action: text_editor::Action) {
        self.ended = None;
        match self.edits.get_mut(&place) {
            Some(edit) => edit.perform(action),
            None => self.draft_mut(place).text.perform(action),
        }
    }

    /// Handle a message for the place that is `open` in a pane.
    pub fn update(
        &mut self,
        message: Message,
        client: &Client,
        open: Option<Place>,
        pane: Pane,
    ) -> Action<Instruction, Message> {
        // These belong to a place or an edit of their own, not to the open
        // place.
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
                    Ok(()) => edit.finish(),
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
        // The open place can have changed since the view was built.
        if let Message::Submit(meant) | Message::Command { place: meant, .. } = &message
            && *meant != place
        {
            return Action::none();
        }
        match message {
            Message::Focus => Action::task(composer::focus(pane.text())),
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
                if edit.is_finished() {
                    self.end_edit(number);
                    return Action::none();
                }
                if !edit.is_ready() {
                    return Action::none();
                }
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
                // A channel as a whole has no address, as it needs a topic
                // first.
                let Some(to) = place.address() else {
                    return Action::none();
                };
                let draft = self.draft_mut(place);
                if !draft.is_ready() {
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
                Action::task(composer::focus(pane.text()))
                    .with_instruction(Instruction::Choose(topic))
            }
            Message::CancelChoice => {
                self.search = None;
                Action::task(composer::focus(pane.text()))
            }
            Message::PasteImage => Action::task(paste_image(place)),
            Message::PreviewAttachment(id) => {
                if self.is_editing(&place) {
                    return Action::none();
                }
                let mut pictures = Vec::new();
                let mut index = None;
                for attachment in &self.draft(&place).attachments {
                    let Some(picture) = attachment.preview() else {
                        continue;
                    };
                    if attachment.id == id {
                        index = Some(pictures.len());
                    }
                    pictures.push(picture);
                }
                let selected =
                    index.and_then(|index| gallery::Selection::at(pictures.into(), index));
                let Some(selected) = selected else {
                    return Action::none();
                };
                let preview = gallery::Message::Preview { selected, pane };
                Action::instruction(Instruction::Pictures(preview))
            }
            Message::RemoveAttachment(id) => {
                self.draft_mut(place).attachments.retain(|it| it.id != id);
                Action::none()
            }
            Message::CancelReply => {
                self.draft_mut(place).reply = None;
                Action::none()
            }
            Message::ShowAnswered(link) => {
                // Keep the focus in the composer.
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

    /// Run a command of the context menu.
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
                // Pictures can't be pasted into an edit.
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

    /// Insert text at the caret, with a space before it if needed.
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

    /// Whether the edit in a place can be replaced. If it has changed text it
    /// can't, and shows an error that says so.
    fn can_release(&mut self, place: &Place) -> bool {
        match self.edits.get_mut(place) {
            Some(edit) if !edit.is_finished() => {
                edit.block();
                false
            }
            _ => true,
        }
    }

    /// End the edit in a place, unless it has changed text. Returns whether the
    /// place is free of edits.
    pub fn release(&mut self, place: &Place) -> bool {
        let is_free = self.can_release(place);
        if is_free {
            self.edits.remove(place);
        }
        is_free
    }

    /// Move the draft of a place to another one, below the text there.
    pub fn carry(&mut self, from: &Place, to: Place) {
        if *from != to
            && let Some(draft) = self.drafts.remove(from)
        {
            self.draft_mut(to).absorb(draft);
        }
    }

    /// Close the list of topics.
    pub fn stop_choosing(&mut self) {
        self.search = None;
    }

    /// Start editing a message with this `content`, unless another edit there
    /// is not finished.
    pub fn edit(&mut self, place: Place, id: i64, content: String, pane: Pane) -> Task<Message> {
        let is_open = self.edits.get(&place).is_some_and(|edit| edit.id == id);
        if !is_open && self.can_release(&place) {
            self.edits.remove(&place);
            self.edits_begun += 1;
            let edit = Edit::new(self.edits_begun, id, content);
            self.edits.show(place, edit);
        }
        composer::focus(pane.text())
    }

    /// Start a reply to a message. It replaces an edit without changes.
    pub fn answer(&mut self, place: Place, reply: Reply, pane: Pane) -> Task<Message> {
        if self.can_release(&place) {
            self.edits.remove(&place);
            self.draft_mut(place).reply = Some(reply);
        }
        composer::focus(pane.text())
    }

    /// Put back a draft that could not be sent. It replaces the draft there,
    /// which must be empty: the two can reply to different messages.
    pub fn recover(&mut self, place: Place, sent: Draft, pane: Pane) -> Task<Message> {
        self.drafts.insert(place, sent);
        composer::focus(pane.text())
    }

    /// These messages were deleted, so they can't be replied to or edited.
    pub fn forget(&mut self, ids: &[i64]) {
        let deleted = self.edits.iter_mut();
        let deleted = deleted.filter(|(_, edit)| ids.contains(&edit.id));
        let mut unchanged = Vec::new();
        for (_, edit) in deleted {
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

    /// Move drafts and edits along with their topics. If a topic moved out of
    /// the user's reach, its draft stays under the old name. The draft of a
    /// channel's own chat stays there, wherever its messages go. The edit that
    /// shows in an `open` place keeps showing.
    pub fn relocate(&mut self, moves: &[Relocation], open: &[Place]) {
        for draft in self.drafts.values_mut() {
            draft.relocate(moves);
        }
        // Take all of them out first, as a topic can get the old name of
        // another.
        let whole = moves.iter().filter(|it| it.follows());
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
                // The visible edit stays on top, so that typing does not go
                // into another edit.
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
    fn attach(&mut self, place: Place, pasted: clipboard::Image, client: &Client) -> Task<Message> {
        let id = self.next_id;
        self.next_id += 1;
        let filename = format!("paste-{id}.png");
        let clipboard::Image { size, rgba, .. } = pasted;
        let pixels = Pixels {
            rgba: rgba.to_vec(),
            width: size.width,
            height: size.height,
        };
        let upload = attachment::upload(client.clone(), filename.clone(), pixels);
        self.draft_mut(place).attachments.push(Attachment {
            id,
            filename,
            // Built once: each clone shares its id, so the renderer keeps its
            // texture.
            handle: image::Handle::from_rgba(size.width, size.height, rgba),
            state: Upload::Uploading,
        });
        Task::perform(upload, move |result| Message::UploadCompleted {
            id,
            result,
        })
    }
}

/// The composer for a `place` that is `open` in a pane. If the channel is
/// `unrolled`, it shows the chosen topic and lets the user change it.
pub fn view<'a>(
    state: &'a State,
    pane: Pane,
    open: Open<'a>,
    place: Place,
    unrolled: bool,
    org: &'a Org,
    settings: Settings<'_>,
) -> Element<'a, Message> {
    let finish = |editor: component::Composer<'a, Message>| -> Element<'a, Message> {
        let editor = if settings.is_compact {
            let id = org.me();
            let user = org.person(id);
            let name = user.map_or("You", |user| user.full_name.as_str());
            editor.compact(
                name,
                settings.names.tone(id, user),
                !settings.hides_timestamps,
                Message::Focus,
            )
        } else {
            editor
        };
        context::target(editor, Message::Context(Target::Text(pane))).into()
    };
    if let Some(edit) = state.edits.get(&place) {
        return finish(editing(edit, pane));
    }
    let draft = state.draft(&place);
    let placeholder = match open {
        Open::Channel(open) if unrolled => match place.name() {
            Some(topic) => {
                format!("Message #{} > {}", open.stream.name, open.title(topic))
            }
            None => format!("Message #{}", open.stream.name),
        },
        Open::Channel(open) => match open.thread(&place) {
            Some(thread) => format!("Message \"{thread}\""),
            None => format!("Message #{}", open.stream.name),
        },
        Open::Direct(open) => format!("Message {}", open.address(settings.several)),
    };
    let destination = open.channel().filter(|_| unrolled).map(|open| {
        let topic = place.name().map(|it| open.title(it).to_owned());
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
            // The editor passes every key press here, also when it is not
            // focused.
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
            let tone = match answered.sender_id {
                Some(id) => settings.names.tone(id, org.person(id)),
                None => Tone::Body,
            };
            let bar = reply::draft(&answered.sender, tone, Message::CancelReply);
            editor.reply(bar.on_press(link))
        }
        None => editor,
    };
    finish(editor)
}

/// The composer while a message is being edited.
fn editing(edit: &Edit, pane: Pane) -> component::Composer<'_, Message> {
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
}

/// Whether a key press is Alt with Up or Down, which switches conversations and
/// must not move the caret.
fn leads_away(key_press: &text_editor::KeyPress) -> bool {
    let is_arrow = matches!(
        key_press.key,
        keyboard::Key::Named(Named::ArrowUp | Named::ArrowDown)
    );
    is_arrow && key_press.modifiers - Modifiers::SHIFT == Modifiers::ALT
}

/// Read a picture from the clipboard, if it has one.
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
    )
    .on_open(Message::PreviewAttachment(attachment.id));
    let target = Target::Attachment {
        id: attachment.id,
        pane,
    };
    context::target(preview, Message::Context(target)).into()
}

/// The commands in the context menu of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Cut,
    Copy,
    Paste,
    SelectAll,
}
