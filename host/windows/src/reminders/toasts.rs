//! The toasts of an app that has no installer.
use super::{Click, Context, Notifier, NOT_FOUND};
use std::{collections::VecDeque, fs, path::Path, ptr::null_mut, sync::Mutex};
use windows::{
    core::{Error, Interface, HSTRING},
    Data::Xml::Dom::XmlDocument,
    Foundation::{IPropertyValue, TypedEventHandler},
    UI::Notifications::{ToastActivatedEventArgs, ToastNotification, ToastNotificationManager},
};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::*,
};

const GROUP: &str = "exact";
/// How many toasts can still hear their click. Older ones stay on screen without one.
const KEPT: usize = 128;

pub struct Toasts {
    /// The app's AppUserModelID.
    id: &'static str,
    name: &'static str,
    icon: Option<&'static [u8]>,
    registered: bool,
    /// A toast reports its click only while the program holds it.
    shown: VecDeque<(String, ToastNotification)>,
}

fn failed(error: Error) -> String {
    format!("Unavailable: Windows could not show the reminder. {error}")
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn check(code: u32) -> Result<(), String> {
    if code == ERROR_SUCCESS {
        return Ok(());
    }
    let error = std::io::Error::from_raw_os_error(code as i32);
    Err(format!("Unavailable: Register the app for toasts: {error}"))
}

/// Name the sender of the toasts for this user, in place of what an earlier version wrote.
fn register(key: &str, name: &str, icon: Option<&Path>) -> Result<(), String> {
    let key = wide(key);
    let icon = icon.map(Path::to_string_lossy);
    for (field, value) in [("DisplayName", Some(name)), ("IconUri", icon.as_deref())] {
        let field = wide(field);
        // SAFETY: The strings are terminated and live through each call.
        let code = unsafe {
            match value.map(wide) {
                Some(value) => RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    field.as_ptr(),
                    REG_SZ,
                    value.as_ptr().cast(),
                    size_of_val(&value[..]) as u32,
                ),
                None => RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), field.as_ptr()),
            }
        };
        if value.is_some() || code != ERROR_FILE_NOT_FOUND {
            check(code)?;
        }
    }
    Ok(())
}

/// Whether this user's Windows knows the sender. Without it, no toast of the app can exist.
fn known(key: &str) -> bool {
    // SAFETY: The strings are terminated and live through the call, which returns no value.
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide("DisplayName").as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    code == ERROR_SUCCESS
}

/// Whether Windows shows the toasts of the sender `id`. Reading registers nothing.
pub fn allowed(id: &str) -> Option<bool> {
    // The answer in `exact test` does not depend on the person's settings.
    if cfg!(feature = "authored-tests") {
        return Some(true);
    }
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&id.into());
    let setting = notifier.and_then(|notifier| notifier.Setting());
    super::shows(setting.map(|s| s.0).map_err(|e| e.code().0))
}

impl Toasts {
    pub fn new(id: &'static str, name: &'static str, icon: Option<&'static [u8]>) -> Self {
        Self {
            id,
            name,
            icon,
            registered: false,
            shown: VecDeque::new(),
        }
    }

    fn key(&self) -> String {
        format!(r"Software\Classes\AppUserModelId\{}", self.id)
    }

    /// `exact build windows` makes no installer, so the first reminder of a run registers the app.
    fn register(&mut self, context: &Context) -> Result<(), String> {
        if self.registered {
            return Ok(());
        }
        // The package has the root of app:/data, where the app names its own files.
        let folder = context.data_dir()?.join("modules").join("notifications");
        let icon = self.icon.map(|bytes| (folder.join("toast.png"), bytes));
        if let Some((file, bytes)) = &icon {
            if fs::read(file).ok().as_deref() != Some(*bytes) {
                fs::create_dir_all(&folder)
                    .and_then(|()| fs::write(file, bytes))
                    .map_err(|e| format!("Unavailable: {}: {e}", file.display()))?;
            }
        }
        register(
            &self.key(),
            self.name,
            icon.as_ref().map(|(file, _)| &**file),
        )?;
        self.registered = true;
        Ok(())
    }
}

fn toast(tag: &str, xml: &str, click: Click) -> windows::core::Result<ToastNotification> {
    let document = XmlDocument::new()?;
    document.LoadXml(&HSTRING::from(xml))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    toast.SetTag(&HSTRING::from(tag))?;
    toast.SetGroup(&HSTRING::from(GROUP))?;
    let click = Mutex::new(Some(click));
    toast.Activated(&TypedEventHandler::<
        ToastNotification,
        windows::core::IInspectable,
    >::new(move |_, args| {
        let mut argument = HSTRING::new();
        let mut reply = HSTRING::new();
        if let Some(args) = args.as_ref() {
            let args = args.cast::<ToastActivatedEventArgs>()?;
            argument = args.Arguments()?;
            if argument.to_string().starts_with("reply-") {
                let input = args.UserInput()?;
                if input.HasKey(&argument)? {
                    reply = input
                        .Lookup(&argument)?
                        .cast::<IPropertyValue>()?
                        .GetString()?;
                }
            }
        }
        if let Some(click) = click.lock().unwrap().take() {
            click(&argument.to_string(), &reply.to_string());
        }
        Ok(())
    }))?;
    Ok(toast)
}

impl Notifier for Toasts {
    fn show(
        &mut self,
        context: &Context,
        tag: &str,
        xml: &str,
        click: Click,
    ) -> Result<(), String> {
        let toast = toast(tag, xml, click).map_err(failed)?;
        // `exact test` keeps its windows off the person's desktop, and its reminders too.
        if cfg!(feature = "authored-tests") {
            return Ok(());
        }
        self.register(context)?;
        let id = HSTRING::from(self.id);
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&id).map_err(failed)?;
        notifier.Show(&toast).map_err(failed)?;
        self.shown.retain(|(shown, _)| shown != tag);
        self.shown.truncate(KEPT - 1);
        self.shown.push_front((tag.to_owned(), toast));
        Ok(())
    }

    /// The toast can be from an earlier run of the app.
    fn remove(&mut self, tag: &str) -> Result<(), String> {
        self.shown.retain(|(shown, _)| shown != tag);
        if cfg!(feature = "authored-tests") || !known(&self.key()) {
            return Ok(());
        }
        let [tag, group, id] = [tag, GROUP, self.id].map(HSTRING::from);
        let removed = ToastNotificationManager::History()
            .and_then(|history| history.RemoveGroupedTagWithId(&tag, &group, &id));
        match removed {
            Err(error) if error.code().0 != NOT_FOUND => Err(format!(
                "Unavailable: Windows could not remove the reminder. {error}"
            )),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(key: &str, field: &str) -> Option<String> {
        let mut value = [0u16; 261];
        let mut bytes = size_of_val(&value) as u32;
        let code = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide(key).as_ptr(),
                wide(field).as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                value.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        (code == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&value[..bytes as usize / 2 - 1]))
    }

    struct Cleanup(String);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(&self.0).as_ptr()) };
        }
    }

    #[test]
    fn registration_follows_the_program_and_leaves_no_stale_icon() {
        let key = format!(r"Software\ExactToastTest-{}", std::process::id());
        assert!(!known(&key));
        let key = Cleanup(key);
        let icon = Path::new(r"C:\My tools\画像.png");
        // A new profile has no key for any sender.
        assert!(!known(&format!(r"{}\sender", key.0)));
        register(&key.0, "Notes", Some(icon)).unwrap();
        assert!(known(&key.0));
        assert_eq!(read(&key.0, "DisplayName").as_deref(), Some("Notes"));
        assert_eq!(read(&key.0, "IconUri").as_deref(), icon.to_str());
        for _ in 0..2 {
            register(&key.0, "Notes 2", None).unwrap();
        }
        assert_eq!(read(&key.0, "DisplayName").as_deref(), Some("Notes 2"));
        assert_eq!(read(&key.0, "IconUri"), None);
    }

    #[test]
    fn a_sender_without_a_toast_may_show_one_and_stays_unregistered() {
        let id = format!("org.exact.ToastTest.Ask.{}", std::process::id());
        assert_eq!(allowed(&id), Some(true));
        assert!(!known(&format!(r"Software\Classes\AppUserModelId\{id}")));
    }

    /// The system parses the document. Nothing is shown.
    #[test]
    fn windows_reads_the_document_and_the_tag() {
        let xml = crate::reminders::xml("Tea & <b>milk</b>\u{1}", Some("at 5\nor 6"), &[]);
        let toast = toast("review", &xml, Box::new(|_, _| ())).unwrap();
        assert_eq!(toast.Tag().unwrap(), "review");
        let text = toast.Content().unwrap().InnerText().unwrap().to_string();
        assert_eq!(text, "Tea & <b>milk</b> at 5\nor 6");
    }

    /// On a Windows desktop, type 42 in the toast and press Send.
    #[test]
    #[ignore = "shows a toast and waits for a person to reply"]
    fn reply_from_a_windows_toast() -> windows::core::Result<()> {
        let id = format!("org.exact.ToastTest.{}", std::process::id());
        let key = format!(r"Software\Classes\AppUserModelId\{id}");
        assert!(!known(&key));
        let key = Cleanup(key);
        register(&key.0, "Toast test", None).unwrap();
        let button = serde_json::json!({
            "title":"Reply", "placeholder":"Type 42", "textInputButtonTitle":"Send"
        });
        let xml = super::super::xml("Type 42 and press Send", None, &[button]);
        let (send, recv) = std::sync::mpsc::channel();
        let click: Click = Box::new(move |argument, reply| {
            let _ = send.send((argument.to_owned(), reply.to_owned()));
        });
        let toast = toast("test", &xml, click)?;
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&id.into())?;
        notifier.Show(&toast)?;
        let answer = recv.recv_timeout(std::time::Duration::from_secs(60));
        notifier.Hide(&toast)?;
        assert_eq!(answer.unwrap(), ("reply-0".to_owned(), "42".to_owned()));
        Ok(())
    }
}
