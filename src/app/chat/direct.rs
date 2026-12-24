//! The welcome text at the start of a direct conversation.

use ui::Element;
use ui::component::direct;

use super::open::Direct;
use crate::app::direct::portrait;

/// The heading above the first message of a direct conversation.
pub fn welcome<'a, Message: 'a>(open: Direct<'a>) -> Element<'a, Message> {
    let Direct { people, org } = open;
    let title = org.title(people);
    let words = if org.is_alone(people) {
        "This is your space for notes and drafts. Only you can see it.".to_owned()
    } else if people.is_group() {
        format!("Welcome to the beginning of the {title} group.")
    } else {
        format!("This is the beginning of your direct message history with {title}.")
    };
    direct::welcome(portrait(org, people), title, words)
}
