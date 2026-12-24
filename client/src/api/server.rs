//! The public settings of a server, which need no account.

use reqwest::redirect::{Attempt, Policy};
use serde::Deserialize;

use crate::address::{self, Url};
use crate::otp::Pad;
use crate::wording::tidy;
use crate::{Secret, error, response, timeout, zulip};

/// The most characters of the name of an organization or a login method.
const NAME: usize = 80;
/// The most browser login methods that are shown.
const METHODS: usize = 12;

/// A server and its login methods, for the login screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub address: address::Server,
    /// The name of the organization, or the host if it has none.
    pub name: String,
    pub icon: Option<Url>,
    pub password: Option<Password>,
    /// The login methods that open a browser.
    pub methods: Vec<Method>,
}

/// What the user signs in with, together with a password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Password {
    Email,
    /// A username or an email address.
    Username,
}

/// A login method that opens a browser, such as an account of another service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Method {
    pub name: String,
    page: Url,
}

impl Method {
    /// The login page to open in the browser. When the user has signed in, the
    /// server redirects the browser to `zulip://login` with the API key,
    /// encrypted with this one-time pad.
    pub fn page(&self, pad: &Pad) -> Secret {
        let mut page = self.page.clone();
        page.query_pairs_mut()
            .append_pair("mobile_flow_otp", &pad.hex());
        String::from(page).into()
    }
}

/// Fetch the name and the login methods of a server. The request has no
/// credentials.
pub async fn fetch(server: &address::Server) -> error::Result<Server> {
    let page = format!("{}/api/v1/server_settings", server.as_str());
    let response = zulip::connections(Policy::custom(redirect))
        .get(page)
        .timeout(timeout::ORDINARY)
        .send()
        .await?;
    // The request may have been redirected from `http` to `https`.
    let address = address::Server::of(response.url()).ok_or(error::Error::Address)?;
    let settings = response::take(response).await?;
    Ok(Server::new(address, settings))
}

/// Follow a redirect only if it stays on the same host and doesn't go from
/// `https` to `http`.
fn redirect(attempt: Attempt<'_>) -> reqwest::redirect::Action {
    const MAX: usize = 5;

    let next = attempt.url();
    let is_same = attempt.previous().last().is_some_and(|last| {
        let is_upgraded = last.scheme() == "http" && next.scheme() == "https";
        last.host_str() == next.host_str() && (last.scheme() == next.scheme() || is_upgraded)
    });
    if is_same && attempt.previous().len() <= MAX {
        attempt.follow()
    } else {
        attempt.stop()
    }
}

/// The response. Everything but the name is optional.
#[derive(Debug, Deserialize)]
struct Settings {
    realm_name: String,
    #[serde(default)]
    realm_icon: Option<String>,
    #[serde(default)]
    email_auth_enabled: bool,
    #[serde(default)]
    authentication_methods: Methods,
    #[serde(default = "yes")]
    require_email_format_usernames: bool,
    #[serde(default)]
    external_authentication_methods: Vec<External>,
}

#[derive(Debug, Default, Deserialize)]
struct Methods {
    /// Whether a password works, either with an email address or with a
    /// directory such as LDAP.
    #[serde(default)]
    password: bool,
}

#[derive(Debug, Deserialize)]
struct External {
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    login_url: String,
}

fn yes() -> bool {
    true
}

impl Server {
    /// The page of the web app where a user can see their API key. If they
    /// aren't signed in there, Zulip asks them to sign in first.
    pub fn key_page(&self) -> String {
        format!("{}/#settings/account-and-privacy", self.address.as_str())
    }

    fn new(address: address::Server, settings: Settings) -> Self {
        let name = tidy(&settings.realm_name, NAME);
        let has_password = settings.email_auth_enabled || settings.authentication_methods.password;
        let password = has_password.then_some(if settings.require_email_format_usernames {
            Password::Email
        } else {
            Password::Username
        });
        let icon = settings
            .realm_icon
            .and_then(|icon| address::resolve(address.as_str(), &icon))
            .filter(|icon| icon.scheme() == "https" || address.has(icon));
        let methods = settings
            .external_authentication_methods
            .into_iter()
            .filter_map(|method| {
                let page = address::resolve(address.as_str(), &method.login_url)?;
                let name = tidy(&method.display_name, NAME);
                (address.has(&page) && !name.is_empty()).then_some(Method { name, page })
            })
            .take(METHODS)
            .collect();
        Self {
            name: if name.is_empty() {
                address.to_string()
            } else {
                name
            },
            address,
            icon,
            password,
            methods,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn server(settings: Value) -> Server {
        let address = address::Server::parse("https://xi.example.com").unwrap();
        Server::new(address, serde_json::from_value(settings).unwrap())
    }

    #[test]
    fn only_the_ways_in_that_a_server_offers_are_there() {
        let xi = server(json!({
            "realm_name": "Linebender",
            "realm_icon": "https://avatars.example.com/8784/icon.png",
            "email_auth_enabled": false,
            "authentication_methods": {"password": false, "github": true},
            "external_authentication_methods": [
                {"name": "github", "display_name": "GitHub", "login_url": "/accounts/login/social/github"},
                {"name": "saml:one", "display_name": "Harbor SSO", "login_url": "/accounts/login/social/saml/one?a=b"},
            ],
        }));
        assert_eq!(xi.password, None);
        let names: Vec<_> = xi.methods.iter().map(|it| it.name.as_str()).collect();
        assert_eq!(names, ["GitHub", "Harbor SSO"]);
        let pad = Pad::from([1; 32]);
        let pages: Vec<_> = xi.methods.iter().map(|it| it.page(&pad)).collect();
        let pad = "01".repeat(32);
        let page = |rest: &str| format!("https://xi.example.com/accounts/login/social/{rest}{pad}");
        assert_eq!(pages[0].reveal(), page("github?mobile_flow_otp="));
        assert_eq!(pages[1].reveal(), page("saml/one?a=b&mobile_flow_otp="));

        let directory = server(json!({
            "realm_name": "Harbor",
            "authentication_methods": {"password": true, "ldap": true},
            "require_email_format_usernames": false,
        }));
        assert_eq!(directory.password, Some(Password::Username));
        assert!(directory.methods.is_empty());
        let plain = server(json!({"realm_name": "Harbor", "email_auth_enabled": true}));
        assert_eq!(plain.password, Some(Password::Email));
    }

    #[test]
    fn a_way_in_that_leads_away_from_the_server_is_left_out() {
        let odd = server(json!({
            "realm_name": " \u{202e} ",
            "realm_icon": "http://elsewhere.example/icon.png",
            "external_authentication_methods": [
                {"display_name": "GitHub", "login_url": "https://elsewhere.example/login"},
                {"display_name": "GitHub", "login_url": "//elsewhere.example/login"},
                {"display_name": "GitHub", "login_url": "http://xi.example.com/login"},
                {"display_name": "GitHub", "login_url": "file:///bin/sh"},
                {"display_name": "", "login_url": "/login"},
                {},
            ],
        }));
        assert_eq!(odd.name, "xi.example.com");
        assert_eq!(odd.icon, None);
        assert!(odd.methods.is_empty(), "{odd:?}");
    }

    /// `SERVER=chat.example.com cargo test real_server -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "asks a real server what it tells anyone"]
    async fn a_real_server_is_understood() {
        let address = std::env::var("SERVER").unwrap();
        let address = address::Server::parse(&address).unwrap();
        let known = fetch(&address).await.unwrap();
        println!("{known:#?}");
        assert!(known.password.is_some() || !known.methods.is_empty());
    }

    #[tokio::test]
    async fn a_server_that_sends_the_request_elsewhere_is_not_followed() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let answered = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let length = stream.read(&mut [0; 1024]).await.unwrap();
            assert!(length > 0);
            let answer = "HTTP/1.1 302 Found\r\nlocation: http://localhost:1/\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
            stream.write_all(answer.as_bytes()).await.unwrap();
        });
        let address = address::Server::parse(&address).unwrap();
        let refused = fetch(&address).await.unwrap_err();
        assert!(matches!(refused, error::Error::Json(_)), "{refused:?}");
        answered.await.unwrap();
    }
}
