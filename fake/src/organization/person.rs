//! A person or a bot in the organization.

use serde_json::{Value, json};

/// A member, a guest or a bot.
#[derive(Debug, Clone)]
pub struct Person {
    pub id: i64,
    pub name: &'static str,
    pub email: String,
    pub role: Role,
    pub presence: Presence,
    /// Whether they have an avatar. The others are shown with their initials.
    pub picture: bool,
    pub timezone: &'static str,
}

/// The role of a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Owner,
    Admin,
    Moderator,
    Member,
    Guest,
    Bot,
    /// A deactivated account.
    Deactivated,
}

/// How recently a person used a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// Active right now.
    Active,
    /// Connected, but idle for a while.
    Idle,
    /// Offline for some hours. Zulip still reports when they were last active.
    Away,
    /// Offline for weeks, so Zulip reports nothing.
    Unseen,
}

impl Person {
    /// The API key of their client. Always 32 characters, as the one-time pad
    /// of a browser sign-in needs.
    pub fn api_key(&self) -> String {
        format!("fa4e{:028x}", self.id)
    }

    /// Their first name in lowercase, which the seeds use to refer to them.
    pub fn handle(&self) -> String {
        self.name
            .split(' ')
            .next()
            .unwrap_or_default()
            .to_lowercase()
    }

    /// Whether the account can receive messages.
    pub fn is_active(&self) -> bool {
        self.role != Role::Deactivated
    }

    /// The address of their avatar, if they have one.
    pub fn avatar_url(&self) -> Option<String> {
        self.picture
            .then(|| format!("/user_avatars/2/{}.png?version=2", self.id))
    }

    /// Their custom profile fields. Empty for bots, guests and deactivated
    /// accounts.
    fn profile(&self) -> Value {
        if matches!(self.role, Role::Bot | Role::Guest | Role::Deactivated) {
            return json!({});
        }
        let pronouns = ["they/them", "she/her", "he/him", "ask me"];
        let about = match self.id {
            9 => {
                "I plan the rounds and keep the boats honest. If a gauge near \
                 you reads something odd, write to me with a picture and the \
                 time, and I come by with the van on the next dry day. I also \
                 have the key to the good shed, and tea."
            }
            _ => "",
        };
        json!({
            "4": {"value": about},
            "1": {"value": pronouns[self.id.unsigned_abs() as usize % 4]},
            "2": {"value": (self.id % 2).to_string()},
            "3": {"value": format!("19{:02}-04-17", 60 + self.id % 40)},
        })
    }

    /// The user object of the API.
    pub fn to_value(&self) -> Value {
        json!({
            "user_id": self.id,
            "email": self.email,
            "delivery_email": self.email,
            "full_name": self.name,
            "avatar_url": self.avatar_url(),
            "avatar_version": 2,
            "is_owner": self.role == Role::Owner,
            "is_admin": matches!(self.role, Role::Owner | Role::Admin),
            "is_guest": self.role == Role::Guest,
            "is_bot": self.role == Role::Bot,
            "bot_type": (self.role == Role::Bot).then_some(1),
            "is_active": self.is_active(),
            "role": match self.role {
                Role::Owner => 100,
                Role::Admin => 200,
                Role::Moderator => 300,
                Role::Member | Role::Bot | Role::Deactivated => 400,
                Role::Guest => 600,
            },
            "timezone": self.timezone,
            "date_joined": "2026-02-03T09:00:00+00:00",
            "profile_data": self.profile(),
        })
    }

    /// The slim presence record of the API, or `None` if there is nothing to
    /// report.
    pub fn slim_presence(&self, now: i64) -> Option<Value> {
        match self.presence {
            Presence::Active => {
                Some(json!({"active_timestamp": now - 20, "idle_timestamp": now - 80}))
            }
            Presence::Idle => {
                Some(json!({"active_timestamp": now - 1_900, "idle_timestamp": now - 40}))
            }
            Presence::Away => {
                Some(json!({"active_timestamp": now - 30_000, "idle_timestamp": now - 30_600}))
            }
            Presence::Unseen => None,
        }
    }
}
