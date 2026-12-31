//! `share` for an embedding that has a share panel (LLP 1069.003).
use super::{Answer, Calls, Host, Http, Launch};
use exact_core_engine::CoreEngine;
use exact_plan::Value;

/// What one `share` offers. An empty argument is an omitted one.
#[derive(Default)]
pub struct Share {
    pub title: Option<String>,
    pub text: Option<String>,
    pub url: Option<String>,
    pub html: Option<String>,
    pub files: Vec<String>,
    /// Takes how the share ended, for `send outcome = share(…)`.
    pub answer: Option<Answer>,
}

impl Share {
    /// `None` when `files` holds something other than text.
    fn read(args: &[Value], answer: Option<Answer>) -> Option<Self> {
        let given = |at: usize| match args.get(at) {
            Some(Value::Option(value)) => value.as_deref(),
            value => value,
        };
        let text = |at| {
            let text = given(at)?.as_str()?;
            (!text.is_empty()).then(|| text.to_owned())
        };
        let files = match given(3) {
            Some(Value::List(files)) => {
                let files = files.iter().map(|file| file.as_str().map(str::to_owned));
                files.collect::<Option<_>>()?
            }
            _ => Vec::new(),
        };
        Some(Self {
            title: text(0),
            text: text(1),
            url: text(2),
            html: text(4),
            files,
            answer,
        })
    }
}

/// Tell the page whether it can share, and whether it can share the app's files.
pub fn can_share<const DATA: bool, const EDITS: bool, const ROUTES: bool, const SELECT: u32>(
    engine: &mut CoreEngine<DATA, EDITS, ROUTES, SELECT>,
    files: bool,
) {
    engine.update_host_facts(|facts| {
        let page = facts.window_page.get_or_insert_default();
        (page.can_share, page.can_share_files) = (true, files);
    });
}

impl<
        C: Calls,
        H: Http,
        const DATA: bool,
        const EDITS: bool,
        const ROUTES: bool,
        const SELECT: u32,
    > Host<C, H, DATA, EDITS, ROUTES, SELECT>
{
    pub(super) fn share(&self, commands: &[(String, Vec<Value>)]) {
        for (_, args) in commands.iter().filter(|(name, _)| name == "share") {
            self.offer(Share::read(args, None));
        }
    }

    /// Dropping the answer makes the mutation fail.
    pub(super) fn send_share(&self, args: &[u8], answer: Answer) {
        let args = Value::decode(&mut exact_plan::bytes::Reader::new(args));
        let args = args.as_ref().ok().and_then(|args| match args {
            Value::List(args) => Some(&args[..]),
            _ => None,
        });
        self.offer(args.and_then(|args| Share::read(args, Some(answer))));
    }

    fn offer(&self, share: Option<Share>) {
        match (&self.browse, share) {
            (Some(launch), Some(share)) => launch(Launch::Share(Box::new(share))),
            _ => eprintln!("share: the arguments or the window cannot be used"),
        }
    }
}
