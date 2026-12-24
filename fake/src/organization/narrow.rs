//! Filters over messages.

use serde_json::Value;

use super::{Organization, Place, message};
use crate::Error;

/// The filters of a request. A message must match all of them.
#[derive(Debug, Clone, Default)]
pub struct Narrow(Vec<Term>);

#[derive(Debug, Clone)]
struct Term {
    negated: bool,
    test: Test,
}

#[derive(Debug, Clone)]
enum Test {
    Channel(i64),
    Topic(String),
    Direct(Vec<i64>),
    DirectIncluding(i64),
    Sender(i64),
    Id(i64),
    Is(String),
    Has(String),
    Words(Vec<String>),
    Anything,
}

impl Narrow {
    /// Read the `narrow` parameter: objects with an operator and an operand,
    /// or the older pairs.
    pub fn parse(
        value: Option<&Value>,
        organization: &Organization,
        viewer: i64,
    ) -> Result<Self, Error> {
        let Some(terms) = value.and_then(Value::as_array) else {
            return Ok(Self::default());
        };
        let terms: Result<_, _> = terms
            .iter()
            .map(|term| Term::parse(term, organization, viewer))
            .collect();
        terms.map(Self)
    }

    /// Filter as an older server does, on which every topic has a name: if
    /// `value` asks for the empty name, nothing matches.
    pub fn naming_topics(mut self, value: Option<&Value>) -> Self {
        let asks_unnamed = |term: &Value| {
            term["operator"] == "topic" && term["operand"].as_str().is_some_and(str::is_empty)
        };
        let mut terms = value.and_then(Value::as_array).into_iter().flatten();
        if terms.any(asks_unnamed) {
            self.0.push(Term {
                negated: true,
                test: Test::Anything,
            });
        }
        self
    }

    /// Whether a message matches all filters for this viewer.
    pub fn admits(
        &self,
        message: &message::Message,
        organization: &Organization,
        viewer: i64,
    ) -> bool {
        self.0
            .iter()
            .all(|term| term.test.admits(message, organization, viewer) != term.negated)
    }

    /// The search terms.
    pub fn words(&self) -> Vec<&str> {
        self.0
            .iter()
            .filter_map(|term| match &term.test {
                Test::Words(words) => Some(words),
                _ => None,
            })
            .flatten()
            .map(String::as_str)
            .collect()
    }
}

impl Term {
    fn parse(term: &Value, organization: &Organization, viewer: i64) -> Result<Self, Error> {
        let (operator, operand) = match term {
            Value::Array(pair) if pair.len() == 2 => (&pair[0], &pair[1]),
            Value::Object(fields) => match (fields.get("operator"), fields.get("operand")) {
                (Some(operator), Some(operand)) => (operator, operand),
                _ => return Err(Error::bad("Invalid narrow: operator or operand missing")),
            },
            _ => return Err(Error::bad("Invalid narrow")),
        };
        let words = operand
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| operand.to_string());
        let operator = operator.as_str().unwrap_or_default();
        let person = |value: &Value| {
            organization
                .person_like(value)
                .ok_or_else(|| Error::bad("Invalid narrow operator: unknown user"))
        };
        let number = || {
            words
                .parse()
                .map_err(|_| Error::bad("Invalid narrow operator: invalid message ID"))
        };
        let test = match operator {
            "channel" | "stream" => Test::Channel(
                organization
                    .channel_like(operand)
                    .ok_or_else(|| Error::bad("Invalid narrow operator: unknown channel"))?
                    .id,
            ),
            "topic" | "subject" => Test::Topic(super::topic::name(&words)),
            "dm" | "pm-with" => {
                let mut people = match operand {
                    Value::Array(people) => people.iter().map(person).collect::<Result<_, _>>()?,
                    Value::String(list) => list
                        .split(',')
                        .map(|email| person(&Value::from(email.trim())))
                        .collect::<Result<Vec<_>, _>>()?,
                    value => vec![person(value)?],
                };
                people.push(viewer);
                match Place::direct(people) {
                    Place::Direct(people) => Test::Direct(people),
                    Place::Channel { .. } => Test::Anything,
                }
            }
            "dm-including" => Test::DirectIncluding(person(operand)?),
            "sender" | "from" if words == "me" => Test::Sender(viewer),
            "sender" | "from" => Test::Sender(person(operand)?),
            "id" => Test::Id(number()?),
            "is" => Test::Is(words),
            "has" => Test::Has(words),
            "search" => Test::Words(
                words
                    .to_lowercase()
                    .split_whitespace()
                    .map(|word| word.trim_matches('"').to_string())
                    .filter(|word| !word.is_empty())
                    .collect(),
            ),
            "near" | "with" | "channels" | "streams" | "in" => Test::Anything,
            _ => {
                return Err(Error::bad(format!(
                    "Invalid narrow operator: unknown operator {operator}"
                )));
            }
        };
        Ok(Self {
            negated: term
                .get("negated")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            test,
        })
    }
}

impl Test {
    fn admits(&self, message: &message::Message, organization: &Organization, viewer: i64) -> bool {
        let content = &message.content;
        match self {
            Self::Channel(id) => message
                .place
                .channel()
                .is_some_and(|(channel, _)| channel == *id),
            Self::Topic(name) => message
                .place
                .channel()
                .is_some_and(|(_, topic)| topic.to_lowercase() == name.to_lowercase()),
            Self::Direct(people) => message.place == Place::Direct(people.clone()),
            Self::DirectIncluding(person) => {
                matches!(&message.place, Place::Direct(people) if people.contains(person))
            }
            Self::Sender(id) => message.sender == *id,
            Self::Id(id) => message.id == *id,
            Self::Is(what) => match what.as_str() {
                "dm" | "private" => matches!(message.place, Place::Direct(_)),
                "unread" => message.unread.contains(&viewer),
                "starred" => message.starred.contains(&viewer),
                "mentioned" => {
                    message.mentions_everyone()
                        || organization
                            .person(viewer)
                            .is_some_and(|person| message.mentions(person.id, person.name))
                }
                "resolved" => message
                    .place
                    .channel()
                    .is_some_and(|(_, topic)| topic.starts_with("✔ ")),
                _ => false,
            },
            Self::Has(what) => match what.trim_end_matches('s') {
                "link" => content.contains("http://") || content.contains("https://"),
                "attachment" => content.contains("/user_uploads/"),
                "image" => {
                    content.contains("/user_uploads/")
                        && [".png", ".jpg", ".gif", ".webp"]
                            .iter()
                            .any(|end| content.contains(end))
                }
                "reaction" => !message.reactions.is_empty(),
                _ => false,
            },
            Self::Words(words) => {
                let topic = message.place.channel().map_or("", |(_, topic)| topic);
                let text = format!("{content} {topic}").to_lowercase();
                words.iter().all(|word| text.contains(word.as_str()))
            }
            Self::Anything => true,
        }
    }
}
