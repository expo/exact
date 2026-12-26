// The app's `tool` lines as WebMCP tools (https://webmachinelearning.github.io/webmcp/).
// A call runs its action in a turn, as a press does, and ends when the work it started has
// settled. The next call then takes its turn. `execute` answers every outcome and never rejects.
if (document.modelContext?.registerTool) {
  const waiting = [], registered = new AbortController();
  const uncertain = 'It may have taken effect. Read before calling again.';
  let running = null, $skipped;
  const commit = turn;
  // A clause reads the page's caches, which belong to a turn.
  const ask = clause => {
    let value;
    if (clause) commit(() => { value = clause(); });
    return value;
  };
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
    answer(call, ...result);
    queueMicrotask(next);
  };
  const refuse = (reason, message) => end('refused', 'none', reason, null, message);
  const finish = call => {
    if (running !== call) return;
    const value = ask(call.tool.returns) ?? null;
    if (ask(call.tool.fails)) end('failed', 'uncertain', '', value, uncertain);
    else end('ok', 'applied', '', value);
  };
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
  // What the page waits for: each read and send that is out, and each reply whose action is due.
  const open = () => [
    /*reads{*/...resources.filter(row => row.pending || row.pendingMore).map(row => row.active),/*}else{*//*}reads*/
    /*writes{*/...mutations.flatMap(m => [...m.active, ...(m.waiting ?? []), Number.isFinite(m.due) && m]),/*}else{*//*}writes*/
  ].filter(Boolean);
  const added = before => open().filter(item => !before.includes(item));
  // A turn that settles work of the call hands it the work that the turn starts.
  turn = body => {
    const call = running;
    if (!call?.work) return commit(body);
    const before = open(), result = commit(body), now = open();
    let settled = false, lost;
    for (const item of call.work) if (!now.includes(item)) {
      call.work.delete(item);
      if (item.controller?.signal.aborted) lost = item;
      else settled = true;
    }
    if (settled) for (const item of added(before)) call.work.add(item);
    else if (lost && call === running) end('superseded', lost.mutation === undefined ? 'applied' : 'uncertain');
    if (!call.work.size) queueMicrotask(() => finish(call));
    return result;
  };
  /*}else{*//*}work*/
  const next = () => {
    if (running || !waiting.length) return;
    const call = running = waiting.shift(), {tool} = call;
    if (ask(tool.available) === false) return refuse('unavailable', 'The tool is not available now');
    let args;
    try {
      args = check(tool.inputSchema, call.input);
    } catch (error) {
      return refuse('arguments', error.message);
    }
    call.timer = setTimeout(() => end('timeout', 'uncertain', '', null, uncertain), 10000);
    $skipped = call.skipped;
    /*work{*/const before = open();/*}else{*//*}work*/
    const verdict = turn(tool.run(...args));
    // A refused turn has put back everything it changed.
    if (verdict !== 'Accepted') return refuse('refused-commit', turn.error?.message ?? 'The page has closed');
    /*work{*/call.work = new Set(added(before));
    if (!call.work.size) /*}else{*//*}work*/finish(call);
  };
  const execute = (tool, input, signal) => new Promise(resolve => {
    const call = {tool, input: input ?? {}, resolve, skipped: [], cancelled: false};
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
  r.addEventListener('exact-retire', () => {
    registered.abort();
    for (const call of waiting.splice(0)) answer(call, 'refused', 'none', 'unavailable', null, 'The page has closed');
    if (running) end('interrupted', 'uncertain', '', null, uncertain);
  }, {once: true});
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
