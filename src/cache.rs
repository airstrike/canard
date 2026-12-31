//! On-disk cache of per-org register-response data.
//!
//! The Zulip `/api/v1/register` endpoint returns the full realm state
//! (users, streams, self-user, realm name + icon URL). That payload rarely
//! changes; caching it lets us paint the sidebar instantly on startup
//! while we asynchronously re-register in the background.
//!
//! Topics are not cached: they are fetched when a channel is opened.
//! Event-queue subscription adds/removes update the live state but do not
//! invalidate the cache on disk; the next successful register will
//! overwrite it with fresh data.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use canard_model::linkifier::Linkifier;
use canard_model::people::People;
use canard_model::profile;
use canard_model::{emoji, folder, stream, user};
use serde::{Deserialize, Serialize};

use crate::org::direct::Newest;
use crate::panes;
use crate::session::{self, Account};
use crate::storage;

/// The data of an organization that is saved for the next start.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Org {
    pub info: canard_model::org::Org,
    pub self_user: user::User,
    pub users: Vec<user::User>,
    pub streams: Vec<stream::Stream>,
    /// Topic counts per stream id, used as a fallback for sidebar
    /// categorization on pre-FL-392 servers where `topics_policy` is
    /// absent. `#[serde(default)]` so cache files written before this
    /// field existed still parse.
    #[serde(default)]
    pub topic_counts: HashMap<i64, usize>,
    /// Realm-level default topics policy (Zulip FL 392+). Persisted so
    /// the sidebar can paint the correct Channels/Forums split on the
    /// very first frame after restart, before register completes.
    /// `#[serde(default)]` preserves compatibility with older cache files.
    #[serde(default)]
    pub realm_topics_policy: Option<stream::topics::Policy>,
    /// The folders that group channels in the sidebar.
    #[serde(default)]
    pub folders: Vec<folder::Folder>,
    /// The custom emoji of the organization.
    #[serde(default)]
    pub custom_emoji: Vec<emoji::Custom>,
    /// What turns text such as `#391` into links.
    #[serde(default)]
    pub linkifiers: Vec<Linkifier>,
    /// Deactivated users and system bots, who can still appear in messages.
    #[serde(default)]
    pub others: Vec<user::User>,
    /// The direct conversations, each with its newest message.
    #[serde(default)]
    pub conversations: Vec<(People, Newest)>,
    /// The custom profile fields of the organization.
    #[serde(default)]
    pub fields: Vec<profile::Field>,
    /// The state that the user changed in the app, such as collapsed groups.
    /// Its fields are at the top level of the JSON.
    #[serde(flatten)]
    pub app: panes::Saved,
}

/// Sanitize a server URL into a filename-safe string.
///
/// Strips the scheme, and replaces characters that aren't allowed in file names
/// with `_`. Keeps the result human-readable for easy inspection.
pub(crate) fn filename_for(server_url: &str) -> String {
    let stripped = server_url
        .strip_prefix("https://")
        .or_else(|| server_url.strip_prefix("http://"))
        .unwrap_or(server_url);
    storage::file_name(stripped)
}

fn folder() -> PathBuf {
    let folder = crate::directory::cache().join("orgs");
    // Each test runs in its own thread, and must not see the files of another.
    #[cfg(test)]
    let folder = folder.join(format!("{:?}", std::thread::current().id()));
    folder
}

/// The cache file of an account.
fn path_for(account: &Account) -> PathBuf {
    folder().join(name_for(account))
}

/// The name of a file that belongs to an account.
pub(crate) fn name_for(account: &Account) -> String {
    let server = filename_for(&account.server_url);
    // Uppercase letters are escaped, because a file system that ignores case
    // would use the same file for addresses that only differ in case.
    let email: String = account
        .email
        .bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'0'..=b'9' | b'.' | b'@' | b'-' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect();
    format!("{server}_{email}.json")
}

/// The cache file from earlier versions, which all accounts on a server shared.
fn shared_path(server_url: &str) -> PathBuf {
    folder().join(format!("{}.json", filename_for(server_url)))
}

/// Load the cache of an account, or `None` if it is missing or corrupt.
pub fn load(account: &Account) -> Option<Org> {
    read(&path_for(account)).or_else(|| {
        let accounts = session::load();
        let has_other = accounts
            .iter()
            .any(|other| other.server_url == account.server_url && !other.is_same(account));
        read(&shared_path(&account.server_url))
            .filter(|shared| !has_other || shared.self_user.email == account.email)
    })
}

/// Save the cache of an account. Errors are only logged, because the data can
/// be loaded from the server again.
pub fn save(account: &Account, cache: &Org) {
    let path = path_for(account);
    let saved = serde_json::to_vec_pretty(cache)
        .map_err(Into::into)
        .and_then(|bytes| storage::write_private(&path, &bytes));
    if let Err(err) = saved {
        tracing::warn!("Failed to write what is kept of an organization: {err}");
    }
}

/// Delete the cache of an account that signed out.
pub fn forget(account: &Account) {
    delete(&path_for(account));
    let shared = shared_path(&account.server_url);
    let mut others = session::load().into_iter();
    let has_other =
        others.any(|other| other.server_url == account.server_url && !other.is_same(account));
    let is_own = || read(&shared).is_some_and(|kept| kept.self_user.email == account.email);
    if !has_other || is_own() {
        delete(&shared);
    }
}

fn delete(path: &Path) {
    match std::fs::remove_file(path) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
            tracing::warn!("Failed to delete what was kept of an organization: {err}");
        }
        _ => {}
    }
}

fn read(path: &Path) -> Option<Org> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture;
    use crate::panes::sidebar::{group, joined};

    #[test]
    fn filename_is_filesystem_safe() {
        assert_eq!(
            filename_for("https://iced.zulipchat.com"),
            "iced.zulipchat.com"
        );
        assert_eq!(filename_for("http://localhost:9991"), "localhost_9991");
        assert_eq!(
            filename_for("zulip.example.com/sub"),
            "zulip.example.com_sub"
        );
    }

    fn account(email: &str) -> Account {
        Account {
            email: email.into(),
            ..fixture::account()
        }
    }

    fn kept(email: &str, hides_muted: bool) -> Org {
        let org = fixture::org();
        Org {
            info: org.info,
            self_user: user::User {
                email: email.into(),
                ..org.users[0].clone()
            },
            users: Vec::new(),
            others: Vec::new(),
            conversations: vec![(People::new([1, 3]), Newest { id: 40, time: None })],
            fields: Vec::new(),
            streams: Vec::new(),
            topic_counts: HashMap::new(),
            realm_topics_policy: None,
            folders: Vec::new(),
            custom_emoji: Vec::new(),
            linkifiers: Vec::new(),
            app: panes::Saved {
                hides_muted,
                ..panes::Saved::default()
            },
        }
    }

    #[test]
    fn two_accounts_on_a_server_have_separate_files() {
        let (ada, other) = (account("ada@harbor.example"), account("Ada@harbor.example"));
        save(&ada, &kept(&ada.email, true));
        save(&other, &kept(&other.email, false));
        assert!(load(&ada).unwrap().app.hides_muted);
        assert!(!load(&other).unwrap().app.hides_muted);
    }

    #[test]
    fn the_file_that_accounts_shared_is_read_for_the_one_it_belongs_to() {
        let (ada, imke) = (
            account("ada@harbor.example"),
            account("imke@harbor.example"),
        );
        let shared = serde_json::to_vec(&kept(&ada.email, true)).unwrap();
        std::fs::create_dir_all(folder()).unwrap();
        std::fs::write(shared_path(&ada.server_url), shared).unwrap();
        session::add(imke.clone()).unwrap();
        // The email address in the profile can differ from the one of the
        // account.
        assert!(load(&imke).is_some());
        session::add(ada.clone()).unwrap();
        assert!(load(&ada).is_some());
        assert!(load(&imke).is_none());
    }

    #[test]
    fn the_files_of_an_account_are_deleted_with_it() {
        let accounts = ["ada@harbor.example", "imke@harbor.example"].map(account);
        let shared = shared_path(&accounts[0].server_url);
        for account in &accounts {
            session::add(account.clone()).unwrap();
            save(account, &kept(&account.email, true));
        }
        let own = serde_json::to_vec(&kept(&accounts[1].email, true)).unwrap();
        std::fs::write(&shared, own).unwrap();
        forget(&accounts[0]);
        assert!(!path_for(&accounts[0]).exists());
        assert!(path_for(&accounts[1]).exists() && shared.exists());
        forget(&accounts[1]);
        assert!(!path_for(&accounts[1]).exists() && !shared.exists());
    }

    #[test]
    fn the_layouts_move_from_the_cache_to_their_own_file() {
        use crate::org;
        use crate::panes::sidebar::layouts::Layout;

        let ada = account("ada@harbor.example");
        let mut old = serde_json::to_value(kept(&ada.email, true)).unwrap();
        old["layouts"] = serde_json::json!([
            { "stream_id": 2, "layout": "gallery", "is_chosen": true },
        ]);
        let write = |value: &serde_json::Value| {
            std::fs::create_dir_all(folder()).unwrap();
            std::fs::write(path_for(&ada), value.to_string()).unwrap();
        };
        write(&old);
        let layout = |org: &org::Org| org.panes.as_ref().unwrap().sidebar.layouts.of(2);
        let mut org = org::Org::new(org::Id(0), ada.clone());
        assert_eq!(layout(&org), Layout::Gallery);
        org.persist();
        assert!(
            !std::fs::read_to_string(path_for(&ada))
                .unwrap()
                .contains("gallery")
        );

        std::fs::remove_file(path_for(&ada)).unwrap();
        let mut org = org::Org::new(org::Id(0), ada.clone());
        assert!(org.panes.is_none());
        let _ = org.connect(canard_client::event_queue::Initial::default());
        assert_eq!(layout(&org), Layout::Gallery);
    }

    #[cfg(unix)]
    #[test]
    fn only_their_owner_can_read_what_is_kept() {
        use std::os::unix::fs::PermissionsExt;

        let ada = account("ada@harbor.example");
        let mode = || {
            let file = std::fs::metadata(path_for(&ada)).unwrap();
            file.permissions().mode() & 0o777
        };
        save(&ada, &kept(&ada.email, true));
        assert_eq!(mode(), 0o600);
        // Files from earlier versions can be readable by others.
        let open = std::fs::Permissions::from_mode(0o644);
        std::fs::set_permissions(path_for(&ada), open).unwrap();
        save(&ada, &kept(&ada.email, true));
        assert_eq!(mode(), 0o600);
    }

    #[test]
    fn round_trip_serialization() {
        let mut topic_counts = HashMap::new();
        topic_counts.insert(42, 5);
        topic_counts.insert(7, 1);
        let mut collapsed = group::Collapsed::default();
        collapsed.toggle(group::Key::Folder(3));
        let mut joined = joined::Topics::default();
        joined.record(
            &crate::fixture::message(1, 1, "boats", 1_000, ""),
            joined::Author::Oneself,
        );
        let cache = Org {
            info: canard_model::org::Org {
                url: "https://example.com".into(),
                name: "Example".into(),
                icon_url: Some("/icon.png".into()),
            },
            self_user: user::User {
                id: 1,
                email: "me@example.com".into(),
                full_name: "Me".into(),
                avatar_url: None,
                is_bot: false,
                is_active: true,
                role: user::Role::Moderator,
                ..user::User::default()
            },
            users: vec![],
            others: Vec::new(),
            conversations: Vec::new(),
            fields: Vec::new(),
            streams: vec![],
            topic_counts,
            realm_topics_policy: Some(stream::topics::Policy::DisableEmptyTopic),
            folders: Vec::new(),
            custom_emoji: Vec::new(),
            linkifiers: Vec::new(),
            app: panes::Saved {
                collapsed: collapsed.clone(),
                hides_muted: true,
                hides_recent: true,
                hides_feed: true,
                joined: joined.clone(),
                ..panes::Saved::default()
            },
        };
        let json = serde_json::to_string(&cache).unwrap();
        let decoded: Org = serde_json::from_str(&json).unwrap();
        assert_eq!(cache.info.url, decoded.info.url);
        assert_eq!(cache.self_user.id, decoded.self_user.id);
        assert_eq!(decoded.self_user.role, user::Role::Moderator);
        assert_eq!(decoded.app.collapsed, collapsed);
        assert_eq!(decoded.app.joined, joined);
        assert!(decoded.app.hides_muted);
        assert!(decoded.app.hides_recent);
        assert!(decoded.app.hides_feed);
        assert_eq!(decoded.topic_counts.get(&42), Some(&5));
        assert_eq!(decoded.topic_counts.get(&7), Some(&1));
        assert_eq!(
            decoded.realm_topics_policy,
            Some(stream::topics::Policy::DisableEmptyTopic)
        );
    }

    /// A cache file written before `topic_counts` existed should still
    /// load; the missing field defaults to an empty map.
    #[test]
    fn loads_legacy_cache_without_topic_counts() {
        let legacy = r#"{
            "info": {
                "url": "https://example.com",
                "name": "Example",
                "icon_url": null
            },
            "self_user": {
                "id": 1,
                "email": "me@example.com",
                "full_name": "Me",
                "avatar_url": null,
                "is_bot": false,
                "is_active": true
            },
            "users": [],
            "streams": [],
            "early": {"joined": 1770109200, "hidden": []}
        }"#;
        let decoded: Org = serde_json::from_str(legacy).unwrap();
        assert_eq!(decoded.info.url, "https://example.com");
        assert!(decoded.topic_counts.is_empty());
        assert_eq!(decoded.self_user.role, user::Role::Member);
        assert!(decoded.app.collapsed.contains(group::Key::Archived));
        assert!(decoded.folders.is_empty());
        assert!(decoded.linkifiers.is_empty());
        assert!(!decoded.app.hides_muted);
        assert!(!decoded.app.hides_recent);
        assert!(!decoded.app.hides_feed);
        assert_eq!(decoded.app.joined, joined::Topics::default());
        assert_eq!(decoded.realm_topics_policy, None);
    }
}
