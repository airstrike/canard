//! The files of the preview cache, limited in size and number. The modification
//! time of a file is the time when it was last used.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fs, io};

use super::entry::{self, Entry};
use crate::storage;

/// The limits of a cache. When it exceeds one, the entries that weren't used
/// for the longest time are deleted.
#[derive(Debug, Clone, Copy)]
pub struct Limit {
    pub bytes: u64,
    pub count: usize,
}

/// The limits for files on disk.
pub const FILES: Limit = Limit {
    bytes: 100 * 1024 * 1024,
    count: 4000,
};

/// The limits for entries that are only kept in memory.
const FLEETING: Limit = Limit {
    bytes: 16 * 1024 * 1024,
    count: 200,
};

/// The age in seconds at which a temporary file counts as abandoned and is
/// deleted.
const DRAFT: i64 = 60 * 60;

/// The size and last use of an entry.
#[derive(Debug, Clone, Copy)]
struct Item {
    size: u64,
    used: i64,
}

/// The entries by name, with their total size.
#[derive(Debug, Default)]
struct Stock {
    items: HashMap<String, Item>,
    total: u64,
}

impl Stock {
    fn put(&mut self, name: String, size: u64, used: i64) {
        self.remove(&name);
        self.total += size;
        self.items.insert(name, Item { size, used });
    }

    fn touch(&mut self, name: &str, now: i64) {
        if let Some(item) = self.items.get_mut(name) {
            item.used = now;
        }
    }

    fn remove(&mut self, name: &str) -> bool {
        let item = self.items.remove(name);
        self.total -= item.map_or(0, |item| item.size);
        item.is_some()
    }

    /// If a limit is exceeded, remove the entries that weren't used for the
    /// longest time, down to 90 % of the limits, so that this is rarely needed.
    /// Returns the names of the removed entries.
    fn shrink(&mut self, limit: Limit) -> Vec<String> {
        let is_over = |stock: &Self, limit: Limit| {
            stock.total > limit.bytes || stock.items.len() > limit.count
        };
        if !is_over(self, limit) {
            return Vec::new();
        }
        let goal = Limit {
            bytes: limit.bytes / 10 * 9,
            count: limit.count / 10 * 9,
        };
        let items = self.items.iter();
        let mut oldest: Vec<_> = items
            .map(|(name, item)| (item.used, name.clone()))
            .collect();
        oldest.sort_unstable();
        let mut gone = Vec::new();
        for (_, name) in oldest {
            if !is_over(self, goal) {
                break;
            }
            self.remove(&name);
            gone.push(name);
        }
        gone
    }
}

/// The cache on disk and in memory. Its methods block on file access.
#[derive(Debug)]
pub struct Shelf {
    folder: PathBuf,
    limit: Limit,
    /// The files on disk. `None` until the folder has been read.
    files: Option<Stock>,
    /// The entries that are only kept in memory.
    fleeting: HashMap<String, Entry>,
    held: Stock,
    /// How often the cache was cleared.
    pub generation: u64,
}

impl Shelf {
    /// A cache in this folder, which doesn't have to exist yet.
    pub fn new(folder: PathBuf, limit: Limit) -> Self {
        Self {
            folder,
            limit,
            files: None,
            fleeting: HashMap::new(),
            held: Stock::default(),
            generation: 0,
        }
    }

    /// The entry for an address, if there is one.
    pub fn get(&mut self, address: &str, now: i64) -> Option<Entry> {
        let name = entry::sum(address.as_bytes());
        if let Some(entry) = self.fleeting.get(&name) {
            self.held.touch(&name, now);
            return Some(entry.clone());
        }
        if !self.files(now).items.contains_key(&name) {
            return None;
        }
        let path = self.folder.join(&name);
        let entry = fs::read(&path).ok().and_then(|file| Entry::read(&file));
        let Some(entry) = entry.filter(|entry| entry.address == address) else {
            tracing::debug!("A kept preview is damaged or from another version");
            self.discard(&name, now);
            return None;
        };
        self.files(now).touch(&name, now);
        stamp(&path, now);
        Some(entry)
    }

    /// Save an entry. `generation` is the one from when its request started. If
    /// the cache was cleared since then, the entry is dropped.
    pub fn put(&mut self, entry: Entry, generation: u64, now: i64) {
        if generation != self.generation {
            return;
        }
        let name = entry::sum(entry.address.as_bytes());
        self.fleeting.remove(&name);
        self.held.remove(&name);
        if entry.is_unreachable {
            self.hold(name, entry, now);
            return;
        }
        if entry.is_temporary {
            self.discard(&name, now);
            self.hold(name, entry, now);
            return;
        }
        let path = self.folder.join(&name);
        let written = entry.write().map_err(io::Error::from).and_then(|file| {
            storage::write_private(&path, &file)?;
            Ok(file.len() as u64)
        });
        match written {
            Ok(size) => {
                stamp(&path, now);
                self.files(now).put(name, size, now);
                self.make_room(now);
            }
            Err(error) => {
                tracing::warn!("A preview was not kept: {error}");
                self.discard(&name, now);
                self.hold(name, entry, now);
            }
        }
    }

    /// The total size of the files, in bytes.
    pub fn size(&mut self, now: i64) -> u64 {
        self.files(now).total
    }

    /// Delete everything.
    pub fn clear(&mut self) -> io::Result<()> {
        self.generation += 1;
        self.fleeting.clear();
        self.held = Stock::default();
        // Files that can't be deleted are found again when the folder is read.
        self.files = None;
        match fs::remove_dir_all(&self.folder) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// Keep an entry in memory only.
    fn hold(&mut self, name: String, entry: Entry, now: i64) {
        let size = entry.write().map_or(0, |file| file.len() as u64);
        self.held.put(name.clone(), size, now);
        self.fleeting.insert(name, entry);
        for name in self.held.shrink(FLEETING) {
            self.fleeting.remove(&name);
        }
    }

    fn discard(&mut self, name: &str, now: i64) {
        if self.files(now).remove(name) {
            delete(&self.folder.join(name));
        }
    }

    fn make_room(&mut self, now: i64) {
        let limit = self.limit;
        for name in self.files(now).shrink(limit) {
            delete(&self.folder.join(name));
        }
    }

    /// The files on disk. The folder is only read the first time.
    fn files(&mut self, now: i64) -> &mut Stock {
        let (folder, limit) = (&self.folder, self.limit);
        self.files.get_or_insert_with(|| {
            let mut stock = list(folder, now);
            for name in stock.shrink(limit) {
                delete(&folder.join(name));
            }
            stock
        })
    }
}

/// Read the files in a folder, and delete those that are too old.
fn list(folder: &Path, now: i64) -> Stock {
    let mut stock = Stock::default();
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    for file in files {
        let Ok(about) = file.metadata() else {
            continue;
        };
        let (Ok(name), true) = (file.file_name().into_string(), about.is_file()) else {
            continue;
        };
        // A time in the future would keep the file forever.
        let used = about.modified().ok().map_or(0, seconds).min(now);
        let is_entry = name.len() == 64 && name.bytes().all(|it| it.is_ascii_hexdigit());
        let most = if is_entry { entry::MAX_AGE } else { DRAFT };
        if now - used > most {
            delete(&file.path());
        } else if is_entry {
            stock.put(name, about.len(), used);
        }
    }
    stock
}

fn delete(path: &Path) {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            tracing::warn!("A kept preview was not deleted: {error}");
        }
        _ => {}
    }
}

/// Set the modification time of a file to the time of its use. If that fails,
/// the file only gets deleted earlier.
fn stamp(path: &Path, now: i64) {
    let time = UNIX_EPOCH + Duration::from_secs(u64::try_from(now).unwrap_or_default());
    let file = fs::OpenOptions::new().write(true).open(path);
    if let Err(error) = file.and_then(|file| file.set_modified(time)) {
        tracing::debug!("The use of a kept preview was not noted: {error}");
    }
}

fn seconds(time: SystemTime) -> i64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embeds::Content;
    use canard_client::site::{Answer, Page, caching};

    const NOW: i64 = 1_800_000_000;

    /// A folder that no other test uses.
    fn folder() -> PathBuf {
        let thread = format!("shelf-{:?}", std::thread::current().id());
        crate::directory::cache().join(thread)
    }

    fn entry(address: &str, is_temporary: bool) -> Entry {
        let page = Page {
            site: None,
            title: "Tides".into(),
            description: None,
            picture: None,
        };
        let answer = Answer {
            content: Some(Content::Page(page)),
            caching: caching::Policy {
                is_temporary,
                ..caching::Policy::default()
            },
        };
        Entry::after(address.into(), None, Ok(answer), NOW)
    }

    fn put(shelf: &mut Shelf, address: &str, now: i64) {
        shelf.put(entry(address, false), shelf.generation, now);
    }

    fn count(folder: &Path) -> usize {
        fs::read_dir(folder).map_or(0, Iterator::count)
    }

    #[test]
    fn what_was_used_the_longest_ago_goes_first() {
        let size = entry("0", false).write().unwrap().len() as u64;
        for limit in [
            Limit {
                bytes: size * 10,
                count: 1000,
            },
            Limit {
                bytes: u64::MAX,
                count: 10,
            },
        ] {
            let mut shelf = Shelf::new(folder(), limit);
            shelf.clear().unwrap();
            for number in 0..10 {
                put(&mut shelf, &number.to_string(), NOW + number);
            }
            assert_eq!(shelf.size(NOW), size * 10);
            assert!(shelf.get("0", NOW + 10).is_some());
            // The times of use are still known after a restart.
            let mut shelf = Shelf::new(folder(), limit);
            put(&mut shelf, "a", NOW + 11);
            assert_eq!(shelf.size(NOW + 11), size * 9);
            assert_eq!(count(&folder()), 9);
            for (address, is_there) in [("0", true), ("1", false), ("2", false), ("3", true)] {
                assert_eq!(
                    shelf.get(address, NOW + 12).is_some(),
                    is_there,
                    "{address}"
                );
            }
        }
    }

    #[test]
    fn the_same_address_takes_room_once() {
        let mut shelf = Shelf::new(folder(), FILES);
        put(&mut shelf, "a", NOW);
        let size = shelf.size(NOW);
        put(&mut shelf, "a", NOW + 1);
        assert_eq!(shelf.size(NOW), size);
    }

    #[test]
    fn files_that_are_of_no_use_are_deleted() {
        let mut shelf = Shelf::new(folder(), FILES);
        for address in ["damaged", "other", "swapped", "fine"] {
            put(&mut shelf, address, NOW);
        }
        let path = |address: &str| folder().join(entry::sum(address.as_bytes()));
        fs::write(path("damaged"), "1 half a fi").unwrap();
        let file = fs::read(path("other")).unwrap();
        fs::write(path("other"), [b"0", &file[1..]].concat()).unwrap();
        fs::copy(path("fine"), path("swapped")).unwrap();
        for address in ["damaged", "other", "swapped"] {
            assert_eq!(shelf.get(address, NOW), None, "{address}");
            assert!(!path(address).exists(), "{address}");
        }
        assert!(shelf.get("fine", NOW).is_some());

        // A crash left a temporary file, and the entry wasn't used for a month.
        let draft = folder().join("a.1-2.new");
        fs::write(&draft, "").unwrap();
        stamp(&draft, NOW);
        let size = Shelf::new(folder(), FILES).size(NOW);
        assert!(size > 0 && draft.exists());
        assert_eq!(Shelf::new(folder(), FILES).size(NOW + DRAFT + 1), size);
        assert!(!draft.exists());
        assert_eq!(
            Shelf::new(folder(), FILES).size(NOW + entry::MAX_AGE + 1),
            0
        );
        assert_eq!(count(&folder()), 0);
    }

    #[test]
    fn what_a_site_wants_on_no_disk_is_only_in_memory() {
        let mut shelf = Shelf::new(folder(), FILES);
        put(&mut shelf, "a", NOW);
        shelf.put(entry("a", true), 0, NOW);
        assert_eq!((shelf.size(NOW), count(&folder())), (0, 0));
        assert!(shelf.get("a", NOW).is_some());
        assert!(Shelf::new(folder(), FILES).get("a", NOW).is_none());
        for number in 0..FLEETING.count {
            shelf.put(entry(&number.to_string(), true), 0, NOW + 1);
        }
        assert!(shelf.fleeting.len() <= FLEETING.count);
        assert!(shelf.get("a", NOW + 1).is_none());
    }

    #[test]
    fn a_visit_from_before_the_cache_was_cleared_leaves_nothing() {
        let mut shelf = Shelf::new(folder(), FILES);
        for is_temporary in [true, false] {
            put(&mut shelf, "a", NOW);
            let before = shelf.generation;
            shelf.clear().unwrap();
            shelf.put(entry("b", is_temporary), before, NOW);
            assert!(shelf.get("a", NOW).is_none() && shelf.get("b", NOW).is_none());
            assert_eq!((shelf.size(NOW), count(&folder())), (0, 0));
        }
    }

    #[test]
    fn a_folder_that_can_not_be_written_to_leaves_it_in_memory() {
        let folder = folder();
        fs::create_dir_all(folder.parent().unwrap()).unwrap();
        fs::write(&folder, "").unwrap();
        let mut shelf = Shelf::new(folder, FILES);
        put(&mut shelf, "a", NOW);
        assert!(shelf.get("a", NOW).is_some());
        assert!(shelf.clear().is_err());
    }
}
