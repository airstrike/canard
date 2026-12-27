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
    Local(Arc<str>),
    Google(Arc<str>),
    Selected(Arc<str>),
}

impl fmt::Display for Item {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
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
        let local = fonts
            .system_families()
            .iter()
            .map(|name| Item::Local(name.as_str().into()));
        let remote = google.iter().map(|name| Item::Google(name.as_str().into()));
        let choices = local.chain(remote).collect();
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
        if self.local().iter().any(|local| local == name) {
            return Task::done(Ok(()));
        }
        let Some(family) = self.fonts.google_catalog().and_then(|it| it.get(name)) else {
            return Task::done(Err(format!("{name} is unavailable.")));
        };
        if registered(name) {
            return Task::done(Ok(()));
        }
        let variants = faces(&family.variants);
        let name = name.to_owned();
        Task::future(async move {
            let client = google::Client::new();
            let download = google::load_variants(&client, &name, &variants);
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

/// Fount caches the individual weights Google returns, even for a requested
/// range. Ask for the exact keys so that reopening Canard works offline.
fn faces(variants: &google::Variants) -> Vec<String> {
    const WEIGHTS: [u16; 4] = [400, 500, 600, 700];
    match variants {
        google::Variants::Static { keys } => {
            let mut selected: Vec<_> = keys
                .iter()
                .filter(|key| {
                    let weight = key.trim_end_matches('i').parse();
                    weight.is_ok_and(|weight| WEIGHTS.contains(&weight))
                })
                .cloned()
                .collect();
            // Some families only come in one lighter or heavier weight.
            if selected.is_empty() {
                selected.extend(keys.first().cloned());
            }
            selected
        }
        google::Variants::Variable { axes } => {
            let weight = axes.iter().find(|axis| axis.tag == "wght");
            let mut weights = WEIGHTS
                .map(|wanted| {
                    weight.map_or(400, |axis| wanted.clamp(axis.min as u16, axis.max as u16))
                })
                .to_vec();
            weights.dedup();
            let mut selected: Vec<_> = weights.iter().map(u16::to_string).collect();
            if axes.iter().any(|axis| axis.tag == "ital") {
                selected.extend(weights.iter().map(|weight| format!("{weight}i")));
            }
            selected
        }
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

    #[test]
    fn requests_use_the_individual_keys_in_founts_cache() {
        let catalog = google::snapshot().unwrap();
        let keys = |name| faces(&catalog.get(name).unwrap().variants);
        for name in ["Inter", "JetBrains Mono", "Fira Code"] {
            assert_eq!(keys(name), ["400", "500", "600", "700"]);
        }
        assert_eq!(keys("Lato"), ["400", "400i", "700", "700i"]);
        assert_eq!(keys("Buda"), ["300"]);
        assert_eq!(keys("Molle"), ["400i"]);
        assert_eq!(keys("League Gothic"), ["400"]);
        for family in catalog.families() {
            let keys = faces(&family.variants);
            assert!(!keys.is_empty(), "{}", family.name);
            for key in &keys {
                assert!(key.trim_end_matches('i').parse::<u16>().is_ok(), "{key}");
            }
        }
    }

    #[test]
    fn variable_faces_stay_within_the_supported_weights_and_styles() {
        let axis = |tag: &str, min, max| google::Axis {
            tag: tag.into(),
            min,
            max,
            default: min,
        };
        let variants = google::Variants::Variable {
            axes: vec![axis("wght", 500.0, 600.0), axis("ital", 0.0, 1.0)],
        };
        assert_eq!(faces(&variants), ["500", "600", "500i", "600i"]);
    }

    #[tokio::test]
    #[ignore = "downloads Google fonts into Fount's cache"]
    async fn google_faces_reopen_without_a_network_request() {
        struct Offline;

        impl google::Fetch for Offline {
            async fn get(&self, url: &str) -> Result<Vec<u8>, fount::Error> {
                panic!("missing cached font for {url}")
            }
        }

        let catalog = google::snapshot().unwrap();
        let client = google::Client::new();
        for name in ["Inter", "JetBrains Mono"] {
            let keys = faces(&catalog.get(name).unwrap().variants);
            let files = google::load_variants(&client, name, &keys).await.unwrap();
            assert_eq!(files.len(), keys.len());
            let cached = google::load_variants(&Offline, name, &keys).await.unwrap();
            assert_eq!(cached.len(), files.len());
            for file in cached {
                assert!(files.contains(&file));
                assert_eq!(testing::first(iced::font::load(file)).await, Some(Ok(())));
            }
            assert!(registered(name));
        }
    }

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
        let choices = catalog.choices.options();
        assert_eq!(
            choices.len(),
            catalog.local().len() + catalog.google().len()
        );
        assert!(
            choices
                .iter()
                .all(|item| matches!(item, Item::Local(_) | Item::Google(_)))
        );
        for name in catalog.local() {
            assert!(!catalog.google().contains(name));
            assert_eq!(testing::first(catalog.load(name)).await, Some(Ok(())));
        }
        let missing = testing::first(catalog.load("missing font")).await.unwrap();
        assert!(missing.is_err());
    }
}
