//! Notifications on Windows, as toasts. The app writes its name for them to the
//! registry of the current user, so no installer is needed.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use windows::Data::Xml::Dom::{XmlDocument, XmlElement};
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    NotificationSetting, ToastNotification, ToastNotificationManager,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
use windows::core::{HSTRING, IInspectable, Interface, Result, h, w};

use super::{Event, Notice, Teller, Trouble};

/// The id of the app for Windows.
const APP: &HSTRING = h!("Canard");

/// The template of a toast. The texts are added as text nodes, so they are
/// never interpreted as markup.
const TOAST: &HSTRING = h!(
    "<toast><header id=\"\" title=\"\" arguments=\"\"/><visual><binding template=\"ToastGeneric\"/></visual><audio/></toast>"
);

pub struct System {
    teller: Teller,
    is_named: bool,
    /// The toasts that were shown. They are kept because a dropped one reports
    /// no clicks.
    shown: HashMap<String, ToastNotification>,
}

impl System {
    pub fn start(teller: Teller) -> Self {
        Self {
            teller,
            is_named: false,
            shown: HashMap::new(),
        }
    }

    /// Whether toasts work is only known after the first one.
    pub fn trouble(&self) -> Option<Trouble> {
        None
    }

    /// Windows requires no permission.
    pub fn ask(&mut self) {}

    pub fn show(&mut self, notice: Notice) {
        let result = match self.try_show(&notice) {
            Ok(NotificationSetting::Enabled) => Ok(()),
            Ok(_) => Err(Trouble::Refused),
            Err(error) => {
                tracing::warn!("Windows did not take a toast: {}", error.code());
                Err(Trouble::Broken)
            }
        };
        self.teller.tell(Event::Checked(result));
    }

    pub fn withdraw(&mut self, keys: &[String]) {
        for key in keys {
            let Some(toast) = self.shown.remove(key) else {
                continue;
            };
            // This fails if the user already closed it.
            let _ = remove(&toast);
        }
    }

    /// Windows has no counts on taskbar icons, only images.
    pub fn count(&mut self, _count: usize) {}

    fn try_show(&mut self, notice: &Notice) -> Result<NotificationSetting> {
        if !self.is_named {
            name_app()?;
            self.is_named = true;
        }
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(APP)?;
        let setting = notifier.Setting().unwrap_or(NotificationSetting::Enabled);
        if setting != NotificationSetting::Enabled {
            return Ok(setting);
        }
        let toast = ToastNotification::CreateToastNotification(&draw(notice)?)?;
        toast.SetTag(&short(&notice.key))?;
        toast.SetGroup(&short(&notice.group))?;
        let (teller, key) = (self.teller.clone(), notice.key.clone());
        toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
            move |_, _| {
                teller.tell(Event::Opened(key.clone()));
                Ok(())
            },
        ))?;
        notifier.Show(&toast)?;
        self.shown.insert(notice.key.clone(), toast);
        Ok(setting)
    }
}

/// Register the name "Canard", which Windows shows above the toasts.
fn name_app() -> Result<()> {
    let name: Vec<u16> = "Canard\0".encode_utf16().collect();
    let size = u32::try_from(size_of_val(name.as_slice())).unwrap_or_default();
    // SAFETY: `name` ends with a zero, has `size` bytes and outlives the call.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Classes\\AppUserModelId\\Canard"),
            w!("DisplayName"),
            REG_SZ.0,
            Some(name.as_ptr().cast()),
            size,
        )
    }
    .ok()
}

fn draw(notice: &Notice) -> Result<XmlDocument> {
    let document = XmlDocument::new()?;
    document.LoadXml(TOAST)?;
    let find = |name: &HSTRING| -> Result<XmlElement> {
        document.GetElementsByTagName(name)?.Item(0)?.cast()
    };
    let header = find(h!("header"))?;
    header.SetAttribute(h!("id"), &short(&notice.group))?;
    let group = notice.subtitle.as_ref().unwrap_or(&notice.title);
    header.SetAttribute(h!("title"), &HSTRING::from(group))?;
    let binding = find(h!("binding"))?;
    for line in [&notice.title, &notice.body] {
        let text = document.CreateElement(h!("text"))?;
        text.AppendChild(&document.CreateTextNode(&HSTRING::from(line))?)?;
        binding.AppendChild(&text)?;
    }
    if !notice.has_sound {
        find(h!("audio"))?.SetAttribute(h!("silent"), h!("true"))?;
    }
    Ok(document)
}

fn remove(toast: &ToastNotification) -> Result<()> {
    let history = ToastNotificationManager::History()?;
    history.RemoveGroupedTagWithId(&toast.Tag()?, &toast.Group()?, APP)
}

/// A hash of a name, because Windows only accepts up to 64 characters.
fn short(name: &str) -> HSTRING {
    let mut hasher = DefaultHasher::new();
    name.hash(&mut hasher);
    HSTRING::from(format!("{:016x}", hasher.finish()))
}
