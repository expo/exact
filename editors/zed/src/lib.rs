use zed_extension_api::{
    register_extension, serde_json::Value, settings::LspSettings, Command, Extension,
    LanguageServerId, Result, Worktree,
};

struct Contract;

impl Extension for Contract {
    fn new() -> Self {
        Self
    }

    /// The command in the user's `lsp` settings, then `exact` on `PATH`. An
    /// extension cannot see a binary that the project itself has built.
    fn language_server_command(
        &mut self,
        id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Command> {
        let binary = LspSettings::for_worktree(id.as_ref(), worktree)?.binary;
        let (path, arguments) = binary.map_or((None, None), |b| (b.path, b.arguments));
        let command = path
            .or_else(|| worktree.which("exact"))
            .ok_or("Install exact: https://exact.expo.dev/docs/start.md. Then restart Zed.")?;
        Ok(Command {
            command,
            args: arguments.unwrap_or_else(|| vec!["lsp".into()]),
            env: worktree.shell_env(),
        })
    }

    fn language_server_initialization_options(
        &mut self,
        id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Option<Value>> {
        Ok(LspSettings::for_worktree(id.as_ref(), worktree)?.initialization_options)
    }
}

register_extension!(Contract);
