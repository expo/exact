// The app's `tool` lines as WebMCP tools (https://webmachinelearning.github.io/webmcp/).
// A call runs its action in a turn, as a press does, and ends when the work it started has
// settled. The next call then takes its turn. `execute` answers every outcome and never rejects.
if (document.modelContext?.registerTool) {
  const waiting = [], registered = new AbortController();
  const uncertain = 'It may have taken effect. Read before calling again.';
  // `settle` answers for the call in the turn that is running, once that turn has a verdict.
  let running = null, settle = null, $skipped;
  /*development{*/r.toolCalls = [];/*}else{*//*}development*/
  const answer = (call, outcome, certainty, reason = '', value = null, message = '') => {
    clearTimeout(call.timer);
    const {skipped} = call, result = {outcome, certainty, reason, stale: false, skipped, value, message};
    /*development{*/r.toolCalls = [...r.toolCalls.slice(-19), {tool: call.tool.name, cancelled: call.cancelled, ...result}];/*}else{*//*}development*/
    call.resolve(result);
  };
  const end = (...result) => {
    const call = running;
    running = null;
    /*views{*/held = null;/*}else{*//*}views*/
    answer(call, ...result);
    queueMicrotask(next);
  };
  const refuse = (reason, message) => end('refused', 'none', reason, null, message);
  // `returns` and `fails` read the page's caches, which belong to a turn.
  const finish = call => turn(() => {
    if (running !== call) return;
    /*views{*/held = null;/*}else{*//*}views*/
    const {returns, fails} = call.tool;
    let value = null, failed = false;
    settle = verdict => verdict !== 'Accepted'
      ? end('failed', 'uncertain', 'refused-commit', null, turn.error.message + '. ' + uncertain)
      : failed ? end('failed', 'uncertain', '', value, uncertain) : end('ok', 'applied', '', value);
    if (returns) value = returns() ?? null;
    if (fails) failed = fails();
  });
  // The arguments in the action's order. `required` lists every parameter in that order.
  const check = ({properties, required}, input) => {
    if (!input || typeof input !== 'object' || Array.isArray(input)) throw Error('The arguments must be an object');
    const extra = Object.keys(input).find(name => !required.includes(name));
    if (extra !== undefined) throw Error('There is no parameter `' + extra + '`');
    return required.map(name => {
      const value = input[name], {type, enum: members} = properties[name];
      if (!Object.hasOwn(input, name)) throw Error('`' + name + '` is missing');
      if (members ? !members.includes(value) : type === 'integer' ? !Number.isInteger(value)
        : type === 'number' ? !Number.isFinite(value) : typeof value !== type)
        throw Error('`' + name + '` must be ' + (members ? 'one of ' + members.join(', ') : 'of type ' + type));
      return value;
    });
  };
  /*work{*/
  // What the page waits for, each with the row or send that names its source: the reads and sends
  // that are out, and the replies whose action is due. A read that `app.ts` serves is known by its
  // number.
  const open = () => new Map([
    /*reads{*/...resources.filter(row => row.pending || row.pendingMore)
      .map(row => [row.appEsm ? row.seq : row.active, row]),/*}else{*//*}reads*/
    /*writes{*/...mutations.flatMap(m => [...[...m.active, ...(m.waiting ?? [])].map(sent => [sent, sent]),
      [Number.isFinite(m.due) && m, m]]),/*}else{*//*}writes*/
  ].filter(([item]) => item));
  const named = ({source}) => /*writes{*/Array.isArray(source) ? source[1] : sourceNames[source] ?? /*}else{*//*}writes*/source;
  // Whether an item left the page without an answer.
  const dropped = (item, {appEsm}) => /*reads{*/appEsm ? !resources.some(row => row.seq === item) : /*}else{*//*}reads*/item.controller?.signal.aborted;
  let before = open();
  const follow = () => {
    const call = running, now = open(), added = [...now].filter(([item]) => !before.has(item));
    before = now;
    if (!call?.work) return;
    let settled = false, lost;
    for (const [item, from] of call.work) if (!now.has(item)) {
      call.work.delete(item);
      if (dropped(item, from)) lost = from;
      else settled = true;
    }
    // The turn that settles some of the call's work can replace the rest. That is the call's own.
    if (settled) for (const [item, from] of added) call.work.set(item, from);
    else if (lost) {
      const sent = lost.mutation !== undefined;
      return end('superseded', sent ? 'uncertain' : 'applied', '', null,
        'Something else on the page replaced the request `' + named(lost) + '`.' + (sent ? ' ' + uncertain : ''));
    }
    if (!call.work.size) {
      call.work = null;
      queueMicrotask(() => finish(call));
    }
  };
  /*}else{*//*}work*/
  /*views{*/
  // The turn of the running call while it waits for the view of the page it opens. The page runs that
  // turn again once the view has loaded, unless `stands` says that another visit has replaced the
  // wait. A turn that does not run again is refused here, and `end` forgets it.
  let held = null;
  const drop = error => {
    turn.error = error;
    held.own('CommitRefused');
  };
  const lapse = () => {
    if (held && !held.missing.stands?.()) drop(Error('Another page opened before this one had loaded'));
  };
  const wait = (own, missing) => {
    held = {own, missing};
    // The page's own reaction to the view comes after this one.
    missing.then(() => queueMicrotask(lapse), error => {
      if (held?.missing === missing) drop(error);
    });
  };
  /*}else{*//*}views*/
  // Each turn of the page ends with this call (`webmcp.rs`).
  turn.settled = verdict => {
    const own = settle;
    settle = null;
    /*views{*/
    const missing = verdict !== 'Accepted' && turn.error?.regionPending;
    if (held) queueMicrotask(lapse);
    if (missing) return own && wait(own, missing);
    /*}else{*//*}views*/
    own?.(verdict);
    /*work{*/follow();
    // A refused reply can be marked failed without a turn.
    if (verdict !== 'Accepted') queueMicrotask(follow);/*}else{*//*}work*/
  };
  // A turn can put its body off, so the body takes the call. A body that runs again keeps its call,
  // and does nothing once that call has ended.
  const next = () => {
    if (!running && waiting.length) start();
  };
  const start = () => {
    /*views{*/let call;/*}else{*//*}views*/
    turn((...mode) => {
      /*views{*/if (call ? running !== call : running || !waiting.length) return;
      held = null;
      call = running ??= waiting.shift();/*}else{*/if (running || !waiting.length) return;
      const call = running = waiting.shift();/*}views*/
      const {tool} = call;
      let refusal;
      settle = verdict => {
        // A refused turn has put back everything it changed.
        if (verdict !== 'Accepted') refuse('refused-commit', turn.error.message);
        else if (refusal) refuse(...refusal);
        /*work{*/else {
          call.work = new Map([...open()].filter(([item]) => !before.has(item)));
          call.timer = setTimeout(() => end('timeout', 'uncertain', '', null, uncertain), 10000);
        }/*}else{*/else queueMicrotask(() => finish(call));/*}work*/
      };
      if (tool.available && !tool.available()) {
        refusal = ['unavailable', 'The tool is not available now'];
        return;
      }
      let args;
      try {
        args = check(tool.inputSchema, call.input);
      } catch (error) {
        refusal = ['arguments', error.message];
        return;
      }
      $skipped = call.skipped;
      tool.run(...args)(...mode);
    });
  };
  const closed = call => answer(call, 'refused', 'none', 'unavailable', null, 'The page has closed');
  const execute = (tool, input, signal) => new Promise(resolve => {
    const call = {tool, input: input ?? {}, resolve, skipped: [], cancelled: false};
    if (registered.signal.aborted) return closed(call);
    const cancel = () => {
      call.cancelled = true;
      const at = waiting.indexOf(call);
      if (at < 0) return;
      waiting.splice(at, 1);
      answer(call, 'refused', 'none', 'cancelled', null, 'The caller cancelled it before it ran');
    };
    waiting.push(call);
    if (signal?.aborted) return cancel();
    signal?.addEventListener('abort', cancel, {once: true});
    next();
  });
  const retire = event => {
    // The browser can show the page again from its back/forward cache.
    if (event.persisted) return;
    registered.abort();
    waiting.splice(0).forEach(closed);
    /*views{*/if (held) return drop(Error('The page has closed'));/*}else{*//*}views*/
    if (running) end('interrupted', 'uncertain', '', null, uncertain);
  };
  r.addEventListener('exact-retire', retire, {signal: registered.signal});
  addEventListener('pagehide', retire, {signal: registered.signal});
  for (const tool of [/*tools*/]) {
    const {run, returns, fails, available, ...described} = tool;
    // Without `exposedTo`, no frame of another origin sees the tool.
    (async () => document.modelContext.registerTool({
      ...described, execute: (input, options) => execute(tool, input, options?.signal),
    }, {signal: registered.signal}))().catch(error => {
      // The permissions policy keeps tools out of a page inside another origin's frame.
      if (!registered.signal.aborted && error?.name !== 'NotAllowedError')
        console.error('exact: the browser did not take the tool ' + tool.name + '.', error);
    });
  }
}
