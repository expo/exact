// The globals of a dataActor source. The bundler binds each free name to its export here and
// drops the ones that no module reads. The host keeps the time.
// Admission refuses the names themselves, so a binding here has another one.
const waiting = /* @__PURE__ */ new Map()

function ask(name, call, ...args) {
  const reply = typeof __exact_turn_host === "function" ? __exact_turn_host("@actor." + call, ...args) : undefined
  if (reply === undefined) {
    throw new ReferenceError(`${name} is available only inside a source that app.json lists in dataActor`)
  }
  return reply
}

function run(id) {
  const timer = waiting.get(id)
  if (!timer) return
  if (!timer.repeats) waiting.delete(id)
  timer.callback(...timer.args)
}

function set(name, callback, delay, repeats, args) {
  if (typeof callback !== "function") throw new TypeError(`${name} requires a function`)
  const id = ask(name, "set", delay | 0, repeats, run)
  waiting.set(id, { callback, repeats, args })
  return id
}

function stop(id) {
  id = Number(id)
  if (waiting.delete(id)) ask("clearTimeout", "clear", id)
}

function startTimeout(callback, delay, ...args) {
  return set("setTimeout", callback, delay, false, args)
}
function startInterval(callback, delay, ...args) {
  return set("setInterval", callback, delay, true, args)
}

export { startTimeout as setTimeout, startInterval as setInterval, stop as clearTimeout, stop as clearInterval }
