use super::api::{
    Context, LoginItem, LoginItemArgs, OpenLoginItemSettingsArgs, Operations, Sender,
    SetLoginItemArgs,
};
use exact_windows_app::{login, modules::launched_at_login};

#[derive(Default)]
pub struct Provider {
    readers: Vec<Sender<LoginItem>>,
}

fn snapshot(change: Option<bool>) -> Result<LoginItem, String> {
    let enabled = login::registration(super::APP_ID, change)?;
    Ok(LoginItem {
        enabled,
        status: if enabled { "enabled" } else { "notRegistered" }.into(),
        launched_at_login: launched_at_login(),
    })
}

impl Operations for Provider {
    fn login_item(
        &mut self,
        _: &Context,
        _: LoginItemArgs,
        reader: Sender<LoginItem>,
    ) -> Result<(), String> {
        reader.send(snapshot(None)?)?;
        self.readers.retain(|r| !r.closed());
        self.readers.push(reader);
        Ok(())
    }

    fn set_login_item(&mut self, _: &Context, args: SetLoginItemArgs) -> Result<LoginItem, String> {
        let value = snapshot(Some(args.enabled))?;
        self.readers.retain(|r| r.send(value.clone()).is_ok());
        Ok(value)
    }

    fn open_login_item_settings(
        &mut self,
        _: &Context,
        _: OpenLoginItemSettingsArgs,
    ) -> Result<bool, String> {
        login::settings()
    }
}
