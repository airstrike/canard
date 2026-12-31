//! Linkifiers: patterns whose matches in messages become links.

use serde_json::{Value, json};

use super::Organization;
use crate::Error;

/// A linkifier of the organization.
#[derive(Debug, Clone)]
pub struct Linkifier {
    pub id: i64,
    pub pattern: String,
    /// The address, with the names of the groups in the pattern as variables.
    pub template: String,
}

impl Organization {
    /// The `realm_linkifiers` array of the API. The first one applies first.
    pub fn linkifiers(&self) -> Value {
        let describe = |linkifier: &Linkifier| {
            json!({
                "id": linkifier.id,
                "pattern": linkifier.pattern,
                "url_template": linkifier.template,
                "example_input": null,
                "reverse_template": null,
                "alternative_url_templates": [],
            })
        };
        self.linkifiers.iter().map(describe).collect()
    }

    /// Add a linkifier after the others. Returns its id.
    pub fn add_linkifier(&mut self, pattern: String, template: String) -> i64 {
        let last = self.linkifiers.iter().map(|it| it.id).max();
        let id = last.unwrap_or(0) + 1;
        self.linkifiers.push(Linkifier {
            id,
            pattern,
            template,
        });
        self.publish_linkifiers();
        id
    }

    /// Remove a linkifier.
    pub fn remove_linkifier(&mut self, id: i64) -> Result<(), Error> {
        let position = self.linkifiers.iter().position(|it| it.id == id);
        let position = position.ok_or_else(|| Error::bad("Linkifier not found."))?;
        self.linkifiers.remove(position);
        self.publish_linkifiers();
        Ok(())
    }

    /// Send the whole list to the clients that can use it.
    fn publish_linkifiers(&mut self) {
        self.publish("realm_linkifiers", |organization, queue| {
            let event = json!({"realm_linkifiers": organization.linkifiers()});
            let is_known = queue.capabilities.url_templates;
            is_known.then_some(event).into_iter().collect()
        });
    }
}
