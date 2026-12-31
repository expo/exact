use super::*;

#[derive(Clone, PartialEq)]
struct Document {
    since: u64,
    generation: u32,
    number: u32,
    source: Arc<str>,
}

#[derive(Clone, Default)]
pub(super) struct Readers {
    session: u64,
    revision: u64,
    documents: Arc<BTreeMap<u32, Document>>,
}

impl Readers {
    pub(super) fn project(engine: &CoreEngine, previous: Option<&Frame>, r: &Revision) -> Self {
        let previous = previous.filter(|f| f.readers.session == r.header.session);
        let mut next = Self {
            session: r.header.session,
            revision: r.header.revision,
            documents: previous
                .filter(|_| r.header.whole == 0)
                .map(|f| f.readers.documents.clone())
                .unwrap_or_default(),
        };
        if !next.documents.is_empty() {
            for removed in &r.removals {
                if removed.table == exact_scene::Table::Node as u32
                    || removed.table == exact_scene::Table::WebViewSource as u32
                {
                    let id = removed.key as u32;
                    if next.documents.contains_key(&id) {
                        Arc::make_mut(&mut next.documents).remove(&id);
                    }
                }
            }
            for node in &r.nodes {
                if next
                    .documents
                    .get(&node.node)
                    .is_some_and(|d| d.generation != node.generation)
                {
                    next.update(engine, previous, node.node);
                }
            }
        }
        for row in &r.webview_sources {
            next.update(engine, previous, row.node);
        }
        next
    }

    fn update(&mut self, engine: &CoreEngine, previous: Option<&Frame>, node: u32) {
        if let Some((target, number, source)) = engine.webview_grant(node) {
            let since = previous
                .and_then(|frame| frame.readers.documents.get(&node))
                .filter(|d| {
                    d.generation == target.generation && d.number == number && d.source == source
                })
                .map_or(self.revision, |d| d.since);
            let doc = Document {
                since,
                generation: target.generation,
                number,
                source,
            };
            if self.documents.get(&node) != Some(&doc) {
                Arc::make_mut(&mut self.documents).insert(node, doc);
            }
        } else if self.documents.contains_key(&node) {
            Arc::make_mut(&mut self.documents).remove(&node);
        }
    }

    fn lookup(&self, session: u64, target: Target) -> Option<&Document> {
        let doc = self.documents.get(&target.node)?;
        (session == self.session
            && target.revision >= doc.since
            && target.revision <= self.revision
            && target.generation == doc.generation)
            .then_some(doc)
    }
}

/// The reader and whether its caller waits for a page decision. Only that caller
/// distinguishes a full queue (success without enqueueing) from a failed post.
pub(crate) fn reader_target(input: &Event) -> (Option<Target>, bool) {
    use exact_scene::NativeEvent;
    let Event::Native {
        target,
        kind,
        request: _request,
        ..
    } = input
    else {
        return (None, false);
    };
    match kind {
        NativeEvent::Message | NativeEvent::Load | NativeEvent::Close => (Some(*target), false),
        #[cfg(any(exact_reader_links, exact_reader_lost))]
        NativeEvent::Navigate => (Some(*target), _request >> 63 != 0),
        #[cfg(exact_reader_place)]
        NativeEvent::DocumentScroll => (Some(*target), false),
        _ => (None, false),
    }
}

impl Projection {
    pub(crate) fn has_reader(&self, target: Target) -> bool {
        self.visible.as_ref().is_some_and(|frame| {
            let readers = &frame.readers;
            readers.lookup(readers.session, target).is_some()
        })
    }
}

impl WorkerCore {
    // A stale post still owes WebKit a reply. Never reuse the previous action's decision.
    pub(super) fn answer_page(&self, request: u64, node: u32, delivered: bool) {
        let decision = self.loaded.engine.native_decision();
        let answer = if delivered && decision.request == request && decision.node == node {
            decision
        } else {
            exact_scene::NativeDecision::new(request, node, 0, 0)
        };
        self.publish_updates([WindowUpdate::Decision(answer)]);
    }

    pub(crate) fn reader_event_current(&self, input: &Event) -> bool {
        let_or_return!(Some(target) = reader_target(input).0 => true);
        let (session, source) = {
            let meta = self.meta.0.lock().unwrap();
            let_or_return!(Some(frame) = meta.appkit.visible.as_ref() => false);
            let readers = &frame.readers;
            return_if!(!readers.documents.contains_key(&target.node) => true);
            let_or_return!(Some(doc) = readers.lookup(readers.session, target) => false);
            (readers.session, doc.source.clone())
        };
        self.loaded
            .engine
            .webview_source_matches(session, target, &source)
    }
}

pub(crate) struct ReaderSize {
    session: u64,
    target: Target,
    document: Document,
    width: f32,
    height: f32,
}

impl ReaderSize {
    pub(crate) fn apply(self, engine: &mut CoreEngine) -> Verdict {
        if engine.webview_size_for_source(
            self.session,
            self.target,
            self.document.number,
            &self.document.source,
            self.width,
            self.height,
        ) {
            Verdict::Accepted
        } else {
            Verdict::Dropped
        }
    }
}

worker_ffi! {
    /// # Safety
    /// Main owns the live worker session and target is readable.
    unsafe fn exact_worker_webview_policy(&worker, session: u64, target: *const Target) -> u32 {
        worker.frame_value(|frame| {
            frame
                .readers
                .lookup(session, *target)
                .map_or(0, |doc| doc.number)
        })
    }

    /// # Safety
    /// The session and target are live. A full queue leaves the observation with the caller.
    unsafe fn exact_worker_webview_sizes(
        &worker,
        session: u64,
        target: *const Target,
        document: u32,
        width: f32,
        height: f32,
    ) -> i32 {
        let target = *target;
        let current = worker.frame_value(|frame| frame.readers.lookup(session, target).cloned());
        let_or_return!(Some(document) = current.filter(|doc| doc.number == document) => 0);
        let size = ReaderSize {
            session,
            target,
            document,
            width,
            height,
        };
        match worker.queue_signal(WorkerSignal::ReaderSize(size)) {
            Ok(_) => 1,
            Err(Verdict::QueueFull) => -1,
            Err(_) => 0,
        }
    }
}
