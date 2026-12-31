//! Windows sends both warm and cold activations to this session's COM class.
use super::{registration::class, Activation};
use std::{sync::mpsc, thread};
use windows::{
    core::{implement, IUnknown, IUnknownImpl, Ref, BOOL, GUID, PCWSTR},
    Win32::{
        Foundation::{CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG},
        System::Com::*,
        UI::Notifications::*,
    },
};

#[implement(IClassFactory, INotificationActivationCallback)]
struct Server {
    sender: String,
    activation: Activation,
}

impl IClassFactory_Impl for Server_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        object: *mut *mut std::ffi::c_void,
    ) -> windows::core::Result<()> {
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        // SAFETY: COM supplies the requested interface id and its output slot.
        unsafe { self.QueryInterface(iid, object).ok() }
    }

    fn LockServer(&self, _: BOOL) -> windows::core::Result<()> {
        Ok(())
    }
}

impl INotificationActivationCallback_Impl for Server_Impl {
    fn Activate(
        &self,
        sender: &PCWSTR,
        argument: &PCWSTR,
        data: *const NOTIFICATION_USER_INPUT_DATA,
        count: u32,
    ) -> windows::core::Result<()> {
        if sender.is_null() || argument.is_null() || count > 4 || (count != 0 && data.is_null()) {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: COM marshals two terminated strings and count pairs valid for this call.
        let text = |s: PCWSTR| {
            unsafe { s.to_string() }.map_err(|_| windows::core::Error::from(E_INVALIDARG))
        };
        if text(*sender)? != self.sender {
            return Err(E_INVALIDARG.into());
        }
        let argument = text(*argument)?;
        let mut reply = String::new();
        if let Some((_, key)) = argument.split_once(':') {
            for i in 0..count {
                let field = unsafe { *data.add(i as usize) };
                if !field.Key.is_null() && !field.Value.is_null() && text(field.Key)? == key {
                    reply = text(field.Value)?;
                    break;
                }
            }
        }
        self.activation.press(&argument, &reply).map_err(|e| {
            eprintln!("Could not open the reminder. {e}");
            windows::core::Error::from(E_FAIL)
        })?;
        Ok(())
    }
}

/// Keep COM off the window thread, whose OLE calls require a single-threaded apartment.
pub struct Listener(mpsc::Sender<()>);

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

pub fn listen(id: &str, activation: Activation) -> Result<Listener, String> {
    let package = super::toasts::package_id()?;
    let clsid = GUID::try_from(class(id, package.is_some()).as_str()).map_err(|e| e.to_string())?;
    let sender = package.unwrap_or_else(|| id.into());
    let (send, stop) = mpsc::channel();
    let (ready, started) = mpsc::sync_channel(1);
    thread::spawn(move || unsafe {
        if let Err(e) = CoInitializeEx(None, COINIT_MULTITHREADED).ok() {
            let _ = ready.send(Err(e));
            return;
        }
        let factory: IClassFactory = Server { sender, activation }.into();
        match CoRegisterClassObject(&clsid, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE) {
            Ok(cookie) => {
                let _ = ready.send(Ok(()));
                let _ = stop.recv();
                let _ = CoRevokeClassObject(cookie);
            }
            Err(e) => {
                let _ = ready.send(Err(e));
            }
        }
        drop(factory);
        CoUninitialize();
    });
    started
        .recv()
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("Cannot receive reminder clicks. {e}"))?;
    Ok(Listener(send))
}
