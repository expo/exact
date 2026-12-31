//! The step of a web page that waits for the action of the app (LLP 1271.009 D12).
//!
//! `NavigationStarting` comes first and says what kind of step it is. The request of the step then
//! pauses in the `Fetch` domain of the DevTools protocol, where it can wait.
//! https://chromedevtools.github.io/devtools-protocol/tot/Fetch/
use serde_json::Value;

/// What a view turns on before its first page, in this order: the DevTools method and its parameters.
/// A service worker and a preloaded page would answer a step without a request that can pause.
pub const START: [(&str, &str); 4] = [
    (
        "Network.enable",
        r#"{"maxTotalBufferSize":0,"maxResourceBufferSize":0}"#,
    ),
    ("Network.setBypassServiceWorker", r#"{"bypass":true}"#),
    ("Preload.enable", "{}"),
    (
        "Fetch.enable",
        r#"{"patterns":[{"resourceType":"Document","requestStage":"Request"}]}"#,
    ),
];

/// A request that waits in the browser: the page's own, or that of a frame in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Paused {
    pub request: String,
    frame: String,
}

impl Paused {
    /// Read the parameters of `Fetch.requestPaused`.
    pub fn read(json: &str) -> Option<Self> {
        let event: Value = serde_json::from_str(json).ok()?;
        let text = |name: &str| event[name].as_str().map(str::to_owned);
        Some(Self {
            request: text("requestId")?,
            frame: text("frameId")?,
        })
    }

    /// Whether the page itself asks, by the answer of `Page.getFrameTree`. Without one, nothing says
    /// that a frame does.
    pub fn of_page(&self, tree: &str) -> bool {
        let tree: Value = serde_json::from_str(tree).unwrap_or_default();
        let page = tree["frameTree"]["frame"]["id"].as_str();
        page.is_none_or(|page| page == self.frame)
    }

    pub fn goes(request: &str) -> (&'static str, String) {
        let request = serde_json::json!({ "requestId": request });
        ("Fetch.continueRequest", request.to_string())
    }

    /// The browser then stays on the page that is there.
    pub fn stops(request: &str) -> (&'static str, String) {
        let request = serde_json::json!({ "requestId": request, "errorReason": "Aborted" });
        ("Fetch.failRequest", request.to_string())
    }
}

/// A step that the app decides about.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub kind: &'static str,
    pub to: String,
    /// The number of its navigation.
    pub navigation: u64,
}

/// A step that waits for the action, under its number.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub number: u64,
    pub step: Step,
    /// The browser still holds its request. Without one, the step was refused as it came.
    pub request: Option<String>,
}

/// The steps of one web view. A page takes one at a time.
#[derive(Default)]
pub struct Holds {
    /// It has started, and its request has not paused yet.
    next: Option<Step>,
    held: Option<Held>,
    /// The page there can have loaded other pages ahead, which open without a request.
    preloads: bool,
    numbers: u64,
}

impl Holds {
    /// Another page is there.
    pub fn arrives(&mut self) {
        self.preloads = false;
    }

    /// The page has rules for what the browser loads ahead.
    pub fn preloads(&mut self) {
        self.preloads = true;
    }

    /// A step starts, or none that the app decides about. Whether its request will pause: a page
    /// loaded ahead takes the place of a GET alone.
    pub fn starts(&mut self, step: Option<Step>, posts: bool) -> bool {
        let pauses = step.is_none() || posts || !self.preloads;
        self.next = step.filter(|_| pauses);
        pauses
    }

    /// The step whose request has paused, unless the app needs no answer.
    pub fn paused(&mut self) -> Option<Step> {
        self.next.take()
    }

    /// Let a step wait, and give its number.
    pub fn hold(&mut self, step: Step, request: Option<String>) -> u64 {
        self.numbers += 1;
        self.held = Some(Held {
            number: self.numbers,
            step,
            request,
        });
        self.numbers
    }

    /// The step that this answer is for, if it still waits.
    pub fn answered(&mut self, number: u64) -> Option<Held> {
        self.held.take_if(|held| held.number == number)
    }

    /// The step that waits comes to nothing. Its request, if the browser has it.
    pub fn drops(&mut self) -> Option<String> {
        self.next = None;
        self.held.take()?.request
    }
}
