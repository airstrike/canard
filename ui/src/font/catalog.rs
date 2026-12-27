//! The families the renderer knows about, plus Fount's offline Google catalog.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use fount::google;
use iced::Task;
use iced::advanced::graphics::text::font_system;
use iced::widget::combo_box;

use super::{MONO_FAMILY, UI_FAMILY};

/// A list shared by the interface and code pickers.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    fonts: Arc<fount::Fount>,
    google: Arc<[String]>,
    pub(crate) choices: Arc<combo_box::State<Item>>,
}

/// Keep the search labels separate from the family names sent to Fount.
#[derive(Debug, Clone)]
pub(crate) enum Item {
    Reset,
    Local(Arc<str>),
    Google(Arc<str>),
    Selected(Arc<str>),
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reset => f.write_str("Restore default"),
            Self::Local(name) => write!(f, "{name} · Local"),
            Self::Google(name) => write!(f, "{name} · Google Fonts"),
            Self::Selected(name) => f.write_str(name),
        }
    }
}

/// Discover the installed fonts, including user fonts, directly from the
/// renderer. Browsing the catalog does not contact Google.
pub fn catalog() -> Task<Catalog> {
    Task::future(async {
        let local = font_system()
            .read()
            .expect("the fonts are not poisoned")
            .families()
            .map(str::to_owned)
            .collect();
        Catalog::discover(local)
    })
}

impl Catalog {
    fn discover(mut local: Vec<String>) -> Self {
        local.retain(|name| {
            !name.starts_with('.')
                && !matches!(
                    name.as_str(),
                    "" | "Canard Emoji"
                        | "Apple Color Emoji"
                        | "Segoe UI Emoji"
                        | "Noto Color Emoji"
                        | "Iced-Icons"
                        | "lucide"
                )
        });
        local.extend([UI_FAMILY.to_owned(), MONO_FAMILY.to_owned()]);
        local.sort();
        local.dedup();
        let mut fonts = fount::Fount::new();
        fonts.set_system_families(local);
        if let Ok(snapshot) = google::snapshot() {
            fonts.set_google_catalog(snapshot);
        }
        let mut google = fonts.families();
        google.retain(|name| fonts.system_families().binary_search(name).is_err());
        let mut choices = vec![Item::Reset];
        choices.extend(
            fonts
                .system_families()
                .iter()
                .map(|name| Item::Local(name.as_str().into())),
        );
        choices.extend(google.iter().map(|name| Item::Google(name.as_str().into())));
        Self {
            fonts: Arc::new(fonts),
            google: google.into(),
            choices: Arc::new(combo_box::State::new(choices)),
        }
    }

    /// Installed fonts and Canard's two bundled families.
    pub fn local(&self) -> &[String] {
        self.fonts.system_families()
    }

    /// Families not already available locally.
    pub fn google(&self) -> &[String] {
        &self.google
    }

    /// Make a chosen family available to every window. Fount reads cached
    /// faces first and downloads only those that are missing.
    pub fn load(&self, name: &str) -> Task<Result<(), String>> {
        if !self.fonts.has_family(name) {
            return Task::done(Err(format!("{name} is unavailable.")));
        }
        if self.local().iter().any(|local| local == name) || registered(name) {
            return Task::done(Ok(()));
        }
        let fonts = self.fonts.clone();
        let name = name.to_owned();
        Task::future(async move {
            let client = google::Client::new();
            let download = google::load(&client, &name, fonts.google_catalog());
            let files = tokio::time::timeout(Duration::from_secs(45), download)
                .await
                .ok()
                .and_then(Result::ok);
            (name, files)
        })
        .then(|(name, files)| {
            let Some(files) = files else {
                return Task::done(Err(format!(
                    "Could not download {name}. Check your connection and try again."
                )));
            };
            Task::batch(files.into_iter().map(iced::font::load))
                .collect()
                .map(move |results| {
                    // iced can accept a file without finding the expected family.
                    if results.iter().all(Result::is_ok) && registered(&name) {
                        Ok(())
                    } else {
                        Err(format!("Could not load {name}."))
                    }
                })
        })
    }
}

fn registered(name: &str) -> bool {
    font_system()
        .read()
        .expect("the fonts are not poisoned")
        .families()
        .any(|family| family == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    #[tokio::test]
    async fn installed_and_bundled_families_take_precedence_over_google() {
        let catalog = Catalog::discover(
            [
                "Roboto",
                ".Hidden",
                "Custom local",
                "Roboto",
                "Canard Emoji",
            ]
            .map(str::to_owned)
            .into(),
        );
        assert_eq!(
            catalog.local(),
            ["Custom local", UI_FAMILY, MONO_FAMILY, "Roboto"]
        );
        assert!(catalog.google().iter().any(|name| name == "Lato"));
        for name in catalog.local() {
            assert!(!catalog.google().contains(name));
            assert_eq!(testing::first(catalog.load(name)).await, Some(Ok(())));
        }
        let missing = testing::first(catalog.load("missing font")).await.unwrap();
        assert!(missing.is_err());
    }
}
