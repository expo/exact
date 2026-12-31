// The provider that answers for a module written in Rust (LLP 1172.008.003 D3). The build puts the
// constants above it: `label`, `worker`, `file`, `integrity`, `types` and `results`/*streams{*/, and `streams`
// with the type and the capacity of each, which is 0 if every value has to arrive/*}else{*//*}streams*/.
const SECONDS = 60;
// The provider's own file can be one folder deeper than the module.
const address = import.meta.url.slice(0, import.meta.url.lastIndexOf("exact-pkg/local/")) + file;
let bytes;
// A page can go offline before the first call, so keep the bytes. A failed request is made again.
const load = () => bytes ??= fetch(address, {integrity}).then(reply => {
  if (!reply.ok) throw Error("HTTP " + reply.status + " for " + address);
  return reply.arrayBuffer();
}).catch(error => { bytes = undefined; throw error; });
load().catch(() => {});

export function implementation() {
  let thread, running, ended, clock;
  const waiting = [];/*streams{*/
  const readers = new Map();
  let last = 0;/*}else{*//*}streams*/
  function end(reason, first = reason) {
    ended ??= reason;
    clearInterval(clock);
    thread?.terminate();
    running?.reject(Error(first));
    for (const call of waiting.splice(0)) call.reject(Error(reason));
    running = undefined;/*streams{*/
    for (const hear of readers.values()) hear({error: reason});/*}else{*//*}streams*/
  }
  function stop(reason, first) {
    console.error("exact: " + label + " ended: " + reason);
    end("provider retired", first);
  }
  function next() {
    if (running || !waiting.length) return;
    running = waiting.shift();
    try { thread.postMessage(running.message); }
    catch (error) {
      // An argument of a script, such as a promise, that no worker can receive.
      running.reject(error);
      running = undefined;
      return next();
    }
    // Count only seconds in which the page shows and runs, so a phone that sleeps ends no call.
    let left = SECONDS;
    clock = setInterval(() => {
      if (document.hidden || --left > 0) return;
      stop("a call took " + SECONDS + " seconds", "provider took too long");
    }, 1000);
  }
  function open(module) {
    const text = URL.createObjectURL(new Blob([worker], {type: "text/javascript"}));
    try { thread = new Worker(text); } finally { URL.revokeObjectURL(text); }
    // The worker answers this first message too, so calls wait for it.
    running = {resolve() {}, reject() {}, message: [module, types, /*streams{*/{...results, ...Object.fromEntries(Object.entries(streams).map(([name, [type]]) => [name, type]))}/*}else{*/results/*}streams*/]};
    thread.onerror = event => { event.preventDefault(); stop(event.message, "provider panicked"); };
    thread.onmessage = ({data}) => {
      /*streams{*/if (data.stream) return readers.get(data.stream)?.(data);
      /*}else{*//*}streams*/      if (data.refused) return end("provider cannot start: " + data.refused);
      if (data.ended !== undefined) return stop(data.ended, "provider panicked");
      const {resolve, reject} = running;
      running = undefined;
      clearInterval(clock);
      data.error === undefined ? resolve(data.value) : reject(Error(data.error));
      next();
    };
    thread.postMessage(running.message);
  }
  async function call(name, args, {signal}/*streams{*/, stream/*}else{*//*}streams*/) {
    const module = await load();
    signal.throwIfAborted();
    if (ended) throw Error(ended);
    if (!thread) open(module);
    return new Promise((resolve, reject) => {
      const call = {resolve, reject, message: [name, args/*streams{*/, stream/*}else{*//*}streams*/]};
      waiting.push(call);
      // The module does not see that the app cancelled a call that runs. Its answer is dropped.
      signal.addEventListener("abort", () => {
        const at = waiting.indexOf(call);
        if (at < 0) return;
        waiting.splice(at, 1);
        reject(signal.reason);
      }, {once: true});
      next();
    });
  }
  /*streams{*/async function* read(name, args, {signal}) {
    const id = ++last, most = streams[name][1], values = [];
    let opened, end, wake;
    const woken = () => wake?.();
    readers.set(id, data => {
      if (!("value" in data)) end ??= data;
      else if (values.push(data.value) > most && most) values.shift();
      woken();
    });
    signal.addEventListener("abort", woken, {once: true});
    try {
      await call(name, args, {signal}, [id, most]);
      opened = true;
      for (;;) {
        signal.throwIfAborted();
        if (values.length) yield values.shift();
        else if (!end) await new Promise(done => { wake = done; });
        else if (end.error === undefined) return;
        else throw Error(end.error);
      }
    } finally {
      signal.removeEventListener("abort", woken);
      readers.delete(id);
      if (opened && !end) {
        waiting.push({resolve() {}, reject() {}, message: [0, id]});
        next();
      }
    }
  }
  // A stream without arguments gets the context alone.
  const sent = Object.keys(streams).map(name => [name, (...given) => read(name, given.length > 1 ? given[0] : {}, given.at(-1))]);
  /*}else{*//*}streams*/const operations = Object.keys(results).map(name => [name, (args, context) => call(name, args, context)]);
  return {...Object.fromEntries(operations), /*streams{*/...Object.fromEntries(sent), /*}else{*//*}streams*/destroy() { end("provider retired"); }};
}
