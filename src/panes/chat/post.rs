//! A message in the list, with its toolbar, reactions and context menus.

use canard_client::link;
use canard_model::message;
use canard_model::user::User;
use ui::component::anchor::Edges;
use ui::component::message::{Failure, Stage};
use ui::component::{self, avatar, context, embed, reply};
use ui::content::markdown;
use ui::interaction::sensor;
use ui::theme::code::Palette;
use ui::{Element, Theme, Widget, icon};

use super::composer::Reply;
use super::open::Open;
use super::outbox::{Outgoing, Progress};
use super::place::Pane;
use super::{content, reactions, time};
use crate::org;
use crate::panes;
use crate::panes::channel;
use crate::panes::context::{Part, Target};
use crate::panes::gallery;
use crate::panes::name;

/// The messages of a message in the list.
#[derive(Debug, Clone)]
pub enum Message {
    /// A link in the message was clicked.
    Link(markdown::Uri),
    /// Start a reply to the message.
    Reply(Reply),
    /// The avatar of this user became visible.
    Seen(i64),
    Reactions(reactions::Message),
    Pictures(gallery::Message),
    /// Open a context menu.
    Context(Target),
    /// The avatar or name of a user was clicked. The profile opens next to it,
    /// at this distance from the pointer.
    Profile {
        id: i64,
        edges: Edges,
    },
    /// Remove the link previews from a message. Asks first, unless `is_sure`.
    Strip {
        id: i64,
        is_sure: bool,
    },
    /// Send a failed message again.
    Retry(u64),
    /// Put a failed message back into the composer.
    Edit(u64),
    /// Discard a failed message.
    Discard(u64),
}

/// A message and what is needed to draw it.
pub struct Post<'a> {
    pub message: &'a message::Message,
    /// The pane that shows it.
    pub pane: Pane,
    /// Its parsed content, if it was parsed.
    pub content: Option<&'a content::Content>,
    /// The outbox entry, if the message is not in the conversation yet.
    pub outgoing: Option<&'a Outgoing>,
    /// Whether the composer for this message has a draft or an edit, so a
    /// failed message can't be put back there.
    pub is_writing: bool,
    pub gallery: &'a gallery::State,
    /// The conversation that is open.
    pub open: Open<'a>,
    /// Whether it shows without a heading, below a message of the same sender.
    pub continues: bool,
    /// Whether it is highlighted because it was just jumped to.
    pub is_marked: bool,
    /// Whether a reply to it is being written.
    pub is_answered: bool,
    /// The message that it replies to, if that is loaded.
    pub answered: Option<&'a message::Message>,
    pub reactions: &'a reactions::State,
}

impl<'a> Post<'a> {
    /// Draw the message.
    pub fn view(self, org: &'a org::Org, settings: Settings<'_>) -> Element<'a, Message> {
        let Self {
            message,
            pane,
            open,
            continues,
            is_marked,
            is_answered,
            answered,
            reactions,
            outgoing,
            is_writing,
            ..
        } = self;
        let sender = org.person(message.sender_id);
        let name = sender.map_or(&message.sender_full_name, |user| &user.full_name);
        let quoted = content::Reply::parse(&message.content, &org.emoji.catalog.standard);

        // The text is dimmed while the message is being sent.
        let is_dim = outgoing.is_some_and(|it| matches!(it.progress, Progress::Sending));
        let body = match self.content {
            Some(parsed) => {
                parsed.view(org, settings.theme, settings.palette, is_dim, Message::Link)
            }
            None => component::message::body(&message.content).into(),
        };
        let starts_group = !continues || quoted.is_some();
        let mut post = component::message::post(body);
        if starts_group || settings.hides_timestamps {
            post = post.time(settings.time(message.timestamp), settings.hides_timestamps);
        }
        if starts_group {
            let author = if settings.is_compact {
                component::message::compact(name)
            } else {
                let avatar = avatar(message.sender_id, name)
                    .picture(panes::avatar::picture(&org.avatar_cache, message.sender_id));
                let avatar = requested(message.sender_id, avatar.into());
                component::message::author(name, avatar)
            }
            .tone(settings.names.tone(message.sender_id, sender))
            .app(sender.is_some_and(|sender| sender.is_bot))
            .on_press(|edges| Message::Profile {
                id: message.sender_id,
                edges,
            })
            .on_menu(Message::Context(Target::Person(message.sender_id)));
            post = post.author(author);
        }
        let post = match quoted {
            Some(reply) => {
                let (quote, link) = quote(&reply, answered, org, settings);
                post.reply(quote, link.map(Message::Link))
            }
            None => post,
        };
        let is_mention = org
            .self_user
            .as_ref()
            .is_some_and(|user| content::mentions(&message.content, user.id, &user.full_name));
        let pictures = self
            .content
            .and_then(|parsed| self.gallery.view(&parsed.pictures))
            .map(|pictures| pictures.map(Message::Pictures).boxed());
        let post = post.mention(is_mention).pictures(pictures);
        if let Some(outgoing) = outgoing {
            let id = outgoing.id;
            let stage = match &outgoing.progress {
                Progress::Arrived(_) => Stage::Arrived,
                Progress::Sending => Stage::Sending {
                    is_late: outgoing.is_late(settings.now),
                },
                Progress::Failed(reason) => Stage::Failed(Failure {
                    reason: reason.into(),
                    on_retry: Some(Message::Retry(id)),
                    on_edit: (!is_writing).then_some(Message::Edit(id)),
                    on_discard: Message::Discard(id),
                }),
            };
            let menu = Message::Context(Target::Outgoing { id, pane });
            return context::target(post.stage(stage), menu).into();
        }
        let post = match reactions.picker(message.id, pane, &org.emoji, Message::Reactions) {
            Some(picker) => {
                post.picker(picker, Message::Reactions(reactions::Message::ClosePicker))
            }
            None => post,
        };
        let own = org.self_user.as_ref().map(|user| user.id);
        let actions = reactions.quick(message, own, &org.emoji, Message::Reactions);
        let actions = if open.is_read_only().is_some() {
            actions
        } else {
            actions.action(
                icon::reply(),
                "Reply",
                Message::Reply(Reply::to(message, org)),
            )
        };
        let linked = self.content.filter(|parsed| !parsed.is_card());
        let previews = linked.map(|parsed| {
            self.gallery
                .view_links(message.id, &parsed.links, settings.previews)
        });
        let is_removable =
            !open.is_archived() && panes::context::can_edit(org, message, settings.now);
        let links = links(previews.unwrap_or_default(), message.id, is_removable);
        let post = post.target(is_marked).replying(is_answered).links(links);
        if open.is_archived() {
            let show = |message_id, emoji| {
                Message::Reactions(reactions::Message::Show { message_id, emoji })
            };
            let post = post.reactions(reactions::counts(message, org, settings.theme, show));
            return with_menu(post.into(), message, pane);
        }
        let chips = reactions::chips(message, org, settings.theme).into_iter();
        let post = post
            .reactions(
                chips
                    .map(|chip| chip.map(Message::Reactions).boxed())
                    .collect(),
            )
            .actions(actions);
        with_menu(post.into(), message, pane)
    }
}

/// The link previews of a message. With `can_go` they have a button to remove
/// them. The caller sets it if the signed-in user may edit the message.
fn links(
    previews: gallery::Previews<'_>,
    id: i64,
    is_removable: bool,
) -> Option<Element<'_, Message>> {
    let is_removable = is_removable && previews.is_removable;
    let is_empty = previews.embeds.is_empty() && previews.sensor.is_none();
    let sensor = previews.sensor.map(|it| it.map(Message::Pictures).boxed());
    let shown = previews.embeds.into_iter().map(|preview| {
        let preview = preview.map(Message::Pictures).boxed();
        if !is_removable {
            return preview;
        }
        embed::with_remove(preview, move |is_sure| Message::Strip { id, is_sure })
    });
    (!is_empty).then(|| embed::list(shown.collect(), sensor))
}

/// Add a context menu to a message, and one to each link, picture and reaction
/// in it.
fn with_menu<'a>(
    post: Element<'a, Message>,
    message: &'a message::Message,
    pane: Pane,
) -> Element<'a, Message> {
    let open = move |part| {
        let id = message.id;
        Message::Context(Target::Post { id, pane, part })
    };
    context::target(post, open(Part::Whole))
        .over(move |pressed| {
            let part = match pressed {
                Message::Link(address) => Part::Link(address),
                Message::Pictures(
                    gallery::Message::Open(selected) | gallery::Message::Browse(selected),
                ) => Part::Picture(selected),
                Message::Pictures(gallery::Message::Visit(url)) => Part::Link(url),
                Message::Reactions(
                    reactions::Message::Add { emoji, .. }
                    | reactions::Message::Remove { emoji, .. },
                ) => {
                    let mut known = message.reactions.iter();
                    let is_there = known.any(|it| it.emoji().is_same(&emoji));
                    return is_there.then(|| open(Part::Reaction(emoji)));
                }
                _ => return None,
            };
            Some(open(part))
        })
        .selected(move |words| open(Part::Selection(words)))
        .into()
}

/// Request the avatar of this user when `avatar` becomes visible.
fn requested<'a>(user_id: i64, avatar: Element<'a, Message>) -> Element<'a, Message> {
    sensor(avatar)
        .key(user_id)
        .on_show(move |_| Message::Seen(user_id))
        .boxed()
}

/// The author of the message that `reply` quotes. If several users have the
/// same name, only an id tells who it is.
fn author<'a>(
    reply: &content::Reply,
    answered: Option<&message::Message>,
    org: &'a org::Org,
) -> Option<&'a User> {
    if let Some(id) = reply.sender_id.or(answered.map(|it| it.sender_id)) {
        return org.person(id);
    }
    let known = org.users.iter().chain(&org.others);
    let mut named = known.filter(|user| user.full_name == reply.sender);
    named.next().filter(|_| named.next().is_none())
}

/// The quote above a reply and its verified message link.
pub(crate) fn quote<'a>(
    reply: &content::Reply,
    answered: Option<&message::Message>,
    org: &'a org::Org,
    settings: Settings<'_>,
) -> (reply::Quote<'a>, Option<markdown::Uri>) {
    let server = org.client.base_url();
    let link = reply
        .link
        .as_ref()
        .filter(|link| link::Target::parse(server, link).is_some());
    let link = link.cloned().or_else(|| org.address_of(answered?));
    let user = author(reply, answered, org);
    let sender = user.map_or_else(|| reply.sender.clone(), |user| user.full_name.clone());
    let quote = reply::quote(sender, reply.preview.iter().cloned(), settings.theme);
    let Some(user) = user else {
        return (quote, link);
    };
    let tone = settings.names.tone(user.id, Some(user));
    let quote = if settings.is_compact {
        quote.tone(tone)
    } else {
        let picture = panes::avatar::picture(&org.avatar_cache, user.id);
        quote.person(user.id, tone, picture)
    };
    (quote, link)
}

/// The settings and the time that all messages are drawn with.
#[derive(Clone, Copy)]
pub struct Settings<'a> {
    pub theme: &'a Theme,
    /// The syntax colors of code.
    pub palette: &'a Palette,
    pub names: name::Style,
    pub channels: channel::Style,
    /// Show the sender beside each message, without avatars.
    pub is_compact: bool,
    /// Show the time only when hovering over a message.
    pub hides_timestamps: bool,
    /// The current time, in Unix seconds.
    pub now: i64,
    /// Whether there are several organizations, so that a direct conversation
    /// names the one it is in.
    pub several: bool,
    /// Whether to load linked sites for a preview.
    pub previews: bool,
}

impl Settings<'_> {
    /// Compact chat and the hover toolbar leave the date to the day divider.
    pub fn time(self, timestamp: i64) -> String {
        if self.is_compact {
            time::compact(timestamp)
        } else if self.hides_timestamps {
            time::clock(timestamp)
        } else {
            time::moment(timestamp, self.now)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use crate::org::emoji::catalog::Standard;

    /// The user that a reply is attributed to, where two users are called Ada
    /// Novak.
    fn answers(line: &str, answered: Option<&message::Message>) -> Option<i64> {
        let mut org = fixture::org();
        org.users.push(fixture::user(70, "Ada Novak"));
        let content = format!("{line}\n```quote\nahoy\n```\nYes");
        let reply = content::Reply::parse(&content, &Standard::default()).unwrap();
        author(&reply, answered, &org).map(|user| user.id)
    }

    #[test]
    fn people_of_the_same_name_are_told_apart_in_a_reply() {
        assert_eq!(answers("@_**Ada Novak|70** said:", None), Some(70));
        assert_eq!(answers("@_**Ada Novak|1** said:", None), Some(1));
        assert_eq!(answers("@_**Ada Novak** said:", None), None);
        let known = fixture::message(5, 70, "", fixture::NOW, "ahoy");
        assert_eq!(answers("@_**Ada Novak** said:", Some(&known)), Some(70));
        assert_eq!(answers("@_**Imke Brandt** said:", None), Some(2));
        assert_eq!(answers("@_**Imke Brandt|999** said:", None), None);
    }
}
