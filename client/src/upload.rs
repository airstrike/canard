//! Files that were uploaded to an organization.

use crate::address::resolve;

/// The file extensions of images that the app can show.
const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

/// The file extensions of videos.
const VIDEOS: [&str; 5] = ["mp4", "mov", "webm", "mkv", "m4v"];

/// The path of an uploaded file on its server: the part of the address after
/// `/user_uploads/`, such as `2/ab/cat.png`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Path(String);

impl Path {
    /// Parse a `link` in a message. `None` if it isn't a file that was uploaded
    /// to this `server`.
    pub fn parse(server: &str, link: &str) -> Option<Self> {
        let home = resolve(server, "/")?;
        let address = resolve(server, link)?;
        let is_home = address.origin() == home.origin()
            && address.username().is_empty()
            && address.password().is_none();
        if !is_home {
            return None;
        }
        let path = address.path().strip_prefix("/user_uploads/")?;
        // An uploaded file has the id of the organization here. Thumbnails and
        // temporary addresses have a word.
        let (organization, file) = path.split_once('/')?;
        let is_file = organization.bytes().all(|byte| byte.is_ascii_digit())
            && !organization.is_empty()
            && !file.is_empty();
        is_file.then(|| Self(path.to_owned()))
    }

    /// The path as the server writes it.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The name of the file, as it is written in the address.
    pub fn name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or(&self.0)
    }

    /// Whether the file is an image, by its extension.
    pub fn is_picture(&self) -> bool {
        self.ends_with(&PICTURES)
    }

    /// Whether the file is a video, by its extension.
    pub fn is_video(&self) -> bool {
        self.ends_with(&VIDEOS)
    }

    /// Whether the file is a GIF, by its extension.
    pub fn is_gif(&self) -> bool {
        self.ends_with(&["gif"])
    }

    fn ends_with(&self, extensions: &[&str]) -> bool {
        self.name().rsplit_once('.').is_some_and(|(_, extension)| {
            extensions
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
    }

    /// The address of the file, relative to the server. It needs the
    /// credentials of an account.
    pub fn link(&self) -> String {
        format!("/user_uploads/{}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: &str = "https://zulip.example.com";

    fn parse(link: &str) -> Option<String> {
        Path::parse(SERVER, link).map(|path| path.as_str().to_owned())
    }

    #[test]
    fn only_files_on_the_same_server_are_uploads() {
        for link in [
            "/user_uploads/2/ab/cat.png",
            "https://zulip.example.com/user_uploads/2/ab/cat.png",
            "https://zulip.example.com:443/user_uploads/2/ab/cat.png?x=1#y",
        ] {
            assert_eq!(parse(link).as_deref(), Some("2/ab/cat.png"), "{link}");
        }
        for link in [
            "https://zulip.example.com.evil.example/user_uploads/2/cat.png",
            "https://zulip.example.com@evil.example/user_uploads/2/cat.png",
            "https://me@zulip.example.com/user_uploads/2/cat.png",
            "http://zulip.example.com/user_uploads/2/cat.png",
            "https://zulip.example.com:444/user_uploads/2/cat.png",
            "//evil.example/user_uploads/2/cat.png",
            "/\\evil.example/user_uploads/2/cat.png",
            "/user_uploads/../api/v1/messages/cat.png",
            "/user_uploads/2/%2e%2e/%2e%2e/api/v1/cat.png",
            "/user_uploads/thumbnail/2/cat.png/840x560.webp",
            "/user_uploads/temporary/key/cat.png",
            "/user_uploads/cat.png",
            "/user_avatars/2/cat.png",
            "javascript:cat.png",
        ] {
            assert_eq!(parse(link), None, "{link}");
        }
    }

    #[test]
    fn pictures_are_known_by_their_name() {
        for (file, is_picture) in [
            ("cat.png", true),
            ("cat.JPG", true),
            ("cat.jpeg", true),
            ("cat.gif", true),
            ("cat.webp", true),
            ("cat.svg", false),
            ("cat.png.zip", false),
            ("png", false),
        ] {
            let path = Path::parse(SERVER, &format!("/user_uploads/2/{file}")).unwrap();
            assert_eq!(path.is_picture(), is_picture, "{file}");
            assert_eq!(path.name(), file);
        }
    }
}
