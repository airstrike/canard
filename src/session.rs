//! The accounts that people signed in with, kept on disk.

use std::path::{Path, PathBuf};
use std::{fs, io};

use canard_client::Secret;
use serde::{Deserialize, Serialize};

use crate::{directory, storage};

/// A saved Zulip account.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub server_url: String,
    pub email: String,
    pub api_key: Secret,
}

impl Account {
    /// Whether both sign the same person in to the same server.
    pub fn is_same(&self, other: &Self) -> bool {
        self.server_url == other.server_url && self.email == other.email
    }
}

pub(crate) fn path() -> PathBuf {
    let folder = directory::data().to_path_buf();
    // Each test runs in its own thread, and must not find what another saved.
    #[cfg(test)]
    let folder = folder.join(format!("{:?}", std::thread::current().id()));
    folder.join("accounts.json")
}

/// What is wrong with the file of the saved accounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// It made no sense, and is kept under another name.
    Damaged,
    Unreadable,
}

/// What was read of the saved accounts.
#[derive(Debug, Default)]
pub struct Saved {
    pub accounts: Vec<Account>,
    pub trouble: Option<Trouble>,
}

/// The saved accounts, or none if they can't be read.
pub fn load() -> Vec<Account> {
    open().accounts
}

/// The saved accounts, or none with what is wrong.
pub fn open() -> Saved {
    read().unwrap_or_else(|err| {
        tracing::error!("Failed to read the saved accounts: {err}");
        Saved {
            trouble: Some(Trouble::Unreadable),
            ..Saved::default()
        }
    })
}

/// Read the saved accounts. A file that is damaged moves out of the way, so
/// that nothing is written over what is left of it.
fn read() -> io::Result<Saved> {
    let path = path();
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(Saved::default());
        }
        Err(err) => return Err(err),
    };
    if let Err(err) = storage::make_private(&path) {
        tracing::warn!("Others may read the saved accounts: {err}");
    }
    match serde_json::from_slice(&bytes) {
        Ok(accounts) => Ok(Saved {
            accounts,
            trouble: None,
        }),
        Err(err) => {
            let kept = set_aside(&path)?;
            // Not what it says, which can have a part of a key.
            let (line, kept) = (err.line(), kept.display());
            tracing::error!("The saved accounts are damaged in line {line}, kept as {kept}");
            Ok(Saved {
                accounts: Vec::new(),
                trouble: Some(Trouble::Damaged),
            })
        }
    }
}

/// Give a file a name that no other has.
fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let name = |number: u32| path.with_extension(format!("damaged-{number}.json"));
    let free = (1..).map(name).find(|path| !path.exists());
    let free = free.ok_or(io::ErrorKind::AlreadyExists)?;
    fs::rename(path, &free)?;
    Ok(free)
}

/// Save these accounts in place of the others.
pub fn save(accounts: &[Account]) -> io::Result<()> {
    storage::write_precious(&path(), &serde_json::to_vec_pretty(accounts)?)
}

/// Save the accounts that are `held`, each in place of an older one of the
/// same person, and forget those that are `gone`. Others that are on the
/// disk stay. Returns what was wrong with the file before.
pub fn keep(held: &[Account], gone: &[Account]) -> io::Result<Option<Trouble>> {
    let Saved {
        mut accounts,
        trouble,
    } = read()?;
    accounts.retain(|saved| !held.iter().chain(gone).any(|it| it.is_same(saved)));
    accounts.extend_from_slice(held);
    save(&accounts)?;
    Ok(trouble)
}

/// Save an account, as if no other was open.
#[cfg(test)]
pub fn add(account: Account) -> io::Result<()> {
    keep(&[account], &[]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::slice;

    #[test]
    fn account_roundtrips_through_json() {
        let account = Account {
            server_url: "https://zulip.example.com".into(),
            email: "user@example.com".into(),
            api_key: "abc123".into(),
        };
        let json = serde_json::to_string(&account).unwrap();
        let parsed: Account = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.server_url, account.server_url);
        assert_eq!(parsed.email, account.email);
        assert_eq!(parsed.api_key, account.api_key);
    }

    #[test]
    fn load_accounts_returns_empty_vec_for_missing_file() {
        assert!(!path().exists());
        let Saved { accounts, trouble } = read().unwrap();
        assert!(accounts.is_empty());
        assert_eq!(trouble, None);
        assert!(load().is_empty());
    }

    fn account(email: &str) -> Account {
        Account {
            email: email.into(),
            ..crate::fixture::account()
        }
    }

    fn remove(account: &Account) -> io::Result<()> {
        keep(&[], slice::from_ref(account)).map(drop)
    }

    fn emails() -> Vec<String> {
        load().into_iter().map(|account| account.email).collect()
    }

    #[test]
    fn accounts_are_there_until_they_are_removed() {
        assert!(load().is_empty(), "there is no file yet");
        add(account("ada@harbor.example")).unwrap();
        add(account("imke@harbor.example")).unwrap();
        add(account("ada@harbor.example")).unwrap();
        assert_eq!(emails(), ["imke@harbor.example", "ada@harbor.example"]);
        remove(&account("imke@harbor.example")).unwrap();
        assert_eq!(emails(), ["ada@harbor.example"]);
    }

    #[test]
    fn a_damaged_file_is_kept_when_someone_signs_in() {
        const DAMAGED: &str = r#"[{"server_url": "https://harbor.example", "email": "a"#;

        add(account("ada@harbor.example")).unwrap();
        for number in 1..=2 {
            fs::write(path(), DAMAGED).unwrap();
            add(account("imke@harbor.example")).unwrap();
            assert_eq!(emails(), ["imke@harbor.example"]);
            let kept = path().with_extension(format!("damaged-{number}.json"));
            assert_eq!(fs::read_to_string(kept).unwrap(), DAMAGED);
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_their_owner_can_read_the_accounts() {
        use std::os::unix::fs::PermissionsExt;

        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let open = || fs::set_permissions(path(), fs::Permissions::from_mode(0o644)).unwrap();
        add(account("ada@harbor.example")).unwrap();
        assert_eq!(mode(&path()), 0o600);
        // From before this was so.
        open();
        assert_eq!(emails().len(), 1);
        assert_eq!(mode(&path()), 0o600);
        open();
        add(account("imke@harbor.example")).unwrap();
        assert_eq!(mode(&path()), 0o600);

        fs::write(path(), "[").unwrap();
        open();
        assert!(load().is_empty());
        let kept = path().with_extension("damaged-1.json");
        assert_eq!(mode(&kept), 0o600);
    }

    #[test]
    fn accounts_that_cannot_be_read_are_not_replaced() {
        // A folder in place of the file.
        fs::create_dir_all(path().join("inside")).unwrap();
        assert!(add(account("ada@harbor.example")).is_err());
        assert!(load().is_empty());
        assert!(path().join("inside").exists());
    }
}
