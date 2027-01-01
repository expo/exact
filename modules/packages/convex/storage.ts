/** A sign-in that outlives the page. The guide is docs/site/pages/typescript.md. */
import type { Auth, Kept } from "@exact/convex"

/** The page passes the lifetime of its actor to the module. */
declare const __exactLogin: { signal: AbortSignal }

type Page = Parameters<NonNullable<Kept["share"]>>[1]

/** Calls `look` when another tab has changed the sign-in, and once at the start. */
function watch(look: () => void, signal: AbortSignal) {
  addEventListener("storage", look, { signal })
  addEventListener("pageshow", look, { signal })
  // A reset asks a new client for `account` again, but not for a `resume` that has answered.
  queueMicrotask(look)
}

/** Follows the sign-in of another tab, or of the client before a reset. */
function follow(page: Page) {
  // The first call can still return what `end` cancelled.
  void page.resume().then(signedIn => signedIn || page.resume()).catch(() => {})
}

/**
 * Gives up the lock `item` when the sign-in or the actor ends, or fails after `ms`. `live` is false
 * from then on, and `stop` is called.
 */
async function locked<T>(
  item: string, page: Page, signal: AbortSignal, run: (live: () => boolean) => Promise<T>,
  ms?: number, stop?: () => void
) {
  let live = true
  let quit!: () => void
  const over = new Promise<undefined>(resolve => {
    quit = () => { live = false; stop?.(); resolve(undefined) }
  })
  signal.addEventListener("abort", quit)
  const take = async () => live ? Promise.race([run(() => live), over]) : undefined
  const work = page.until((navigator.locks ? navigator.locks.request(item, take) : take())
    // The client of an ended actor would take an answer for the end of the session.
    .then(answer => signal.aborted ? new Promise<never>(() => {}) : answer))
  try { return await (ms ? page.within(ms, work) : work) } finally {
    quit()
    signal.removeEventListener("abort", quit)
  }
}

/**
 * Keeps a refresh token in localStorage. Use a distinct name for each app on the origin.
 *
 * The entry is an identifier, new for each sign-in, and the token. A tab changes it only while it
 * holds the lock of that name, or to sign out after three seconds without the lock or an answer.
 */
export function keptInStorage(name: string): Kept {
  const item = "exact.convex " + name
  const { signal } = __exactLogin
  let page: Page
  // The identifier that this page follows. "" is nobody, or a sign-in that the browser cannot keep.
  let own: string | undefined
  let entering: Promise<unknown> | undefined

  /** An entry that cannot be read counts as this page's own, without a token. */
  function stored(): [id: string, token: string] {
    try {
      const [id, token] = JSON.parse(localStorage.getItem(item) ?? '["",""]')
      return [id, token]
    } catch { return [own ?? "", ""] }
  }

  function save(id: string, token: string) {
    own = id
    try { localStorage.setItem(item, JSON.stringify([id, token])) } catch {
      own = ""
      // The next tab must not find a token that this one has spent.
      try { localStorage.removeItem(item) } catch {}
    }
  }

  function drop(id: string) {
    if (stored()[0] === id) localStorage.removeItem(item)
    if (own === id) own = ""
  }

  const lock = <T>(run: (live: () => boolean) => Promise<T>, ms?: number) =>
    locked(item, page, signal, run, ms)

  /** Follows a sign-in or a sign-out of another tab, or of the client before a reset. */
  function look() {
    const [id] = stored()
    if (entering || id === (own ?? "")) return
    own = ""
    page.end("")
    if (id) follow(page)
  }

  return {
    async read() {
      if (entering) return null
      const [id, token] = stored()
      own = id
      return token || null
    },
    // The calls below write under the lock.
    async write() {},
    async remove() {
      const id = own ?? stored()[0]
      if (!id) return
      // The package cancels what waits right after this call.
      await null
      await lock(async () => drop(id), 3000).catch(() => drop(id))
    },
    share(auth, shared) {
      page = shared
      watch(look, signal)
      return {
        signIn(mutate, ...login) {
          own = ""
          const run = lock(async live => {
            try { localStorage.removeItem(item) } catch {}
            const answer = await auth.signIn(mutate, ...login)
            if (live() && "refreshToken" in answer) {
              save(crypto.getRandomValues(new Uint32Array(4)).join(), answer.refreshToken)
            }
            return answer
          }, 15_000).finally(() => { if (entering === run) entering = undefined })
          entering = run
          return run as ReturnType<typeof auth.signIn>
        },
        async refresh(mutate, token) {
          const id = own
          return (await lock(async live => {
            if (!id) return auth.refresh(mutate, token)
            const [now, newest] = stored()
            if (now !== id) return look()
            // Another tab's write can arrive after its lock. Convex Auth 2.1 accepts the token that
            // was exchanged last until a newer one is used, and REFRESH_GRACE_MS (5 seconds) keeps
            // such repeats out of its limit.
            const next = await auth.refresh(mutate, newest || token)
            if (!live()) return
            if (stored()[0] !== id) return look()
            if (next) save(id, next.refreshToken)
            return next
          }))!
        },
        async signOut(mutate, token) {
          const id = own
          await lock(async live => {
            const [now, newest] = id ? stored() : []
            await auth.signOut(mutate, now === id && newest || token).catch(() => {})
            if (id && live()) drop(id)
          }, 3000).catch(() => { if (id) drop(id) })
        },
      }
    },
  }
}

/** What `keptInCookie` resumes before it knows the session. It is no identifier. */
const START = " "

/** `id` names the session and is no secret. `accessToken` is the token for Convex. */
export type CookieSession = { accessToken: string; id: string }

/**
 * A server that keeps the session in an `HttpOnly` cookie. Give `init` to each `fetch`. It sends the
 * cookie, and it stops the request when the sign-in ends, so that no late reply changes the cookie.
 */
export interface CookieServer<Login extends unknown[]> {
  signIn(init: RequestInit, ...login: Login): Promise<CookieSession | { refused: string }>
  /** Whose cookie it is. Resolves to null if nobody's. A rejection is tried again later. */
  refresh(init: RequestInit): Promise<CookieSession | null>
  /** Ends the session and removes the cookie. */
  signOut(init: RequestInit): Promise<unknown>
}

/**
 * Keeps a sign-in in a cookie that no script can read. Use a distinct name for each app on the
 * origin.
 *
 * The entry in localStorage tells the other tabs who is signed in. It is "+" and the identifier of a
 * session, or "-" and the identifier while its cookie waits for the sign-out. "-" alone is a sign-out
 * before the server said whose cookie it is. The session of the cookie can then be a newer person's,
 * so the page neither ends nor shows it.
 */
export function keptInCookie<Login extends unknown[]>(
  name: string, server: CookieServer<Login>
): Auth<Login> {
  const item = "exact.convex " + name
  const { signal } = __exactLogin
  let page: Page
  // The session that this page follows.
  let own = ""
  let entering: Promise<unknown> | undefined
  // The entry if localStorage refuses it. Then only the channel has it for the other tabs.
  let unkept: string | undefined
  const channel = typeof BroadcastChannel === "undefined" ? undefined : new BroadcastChannel(item)
  // Whether a sign-out of this page could not remove the cookie.
  let stays = false
  // Why this page cannot keep a sign-in.
  let unfit: Error | undefined

  function entry(): string {
    if (unkept !== undefined) return unkept
    try { return localStorage.getItem(item) ?? "" } catch { return "" }
  }
  const signedIn = (text = entry()) => text[0] === "+" ? text.slice(1) : ""

  function put(text: string) {
    if (entry() === text) return
    try {
      if (text) localStorage.setItem(item, text)
      else localStorage.removeItem(item)
      unkept = undefined
    } catch {
      unkept = text
      try { localStorage.removeItem(item) } catch {}
    }
    channel?.postMessage(unkept)
  }

  function refuse(reason: string): never { throw unfit = Error(reason) }
  const unheard = () => refuse("This browser cannot write localStorage and has no BroadcastChannel, "
    + "so a sign-out would not reach the other tabs. `keptInCookie` needs one of them")

  /** Refuses a sign-in whose end would not reach the other tabs. */
  function connected() {
    if (channel) return
    try {
      localStorage.setItem(item + " check", "")
      localStorage.removeItem(item + " check")
    } catch { unheard() }
  }

  /** Sessions without an identifier would all look like the same person's. */
  function named<Answer extends CookieSession | { refused: string } | null>(answer: Answer): Answer {
    if (answer && !("refused" in answer) && (typeof answer.id !== "string" || !answer.id)) {
      refuse("The session of `keptInCookie` has no `id`. Better Auth puts it in the "
        + "`sessionId` claim of the token for Convex")
    }
    return answer
  }

  function enter({ accessToken, id }: CookieSession) {
    put("+" + id)
    // Storage can have room for the check but not for the entry.
    if (unkept && !channel) {
      unkept = undefined
      unheard()
    }
    own = id
    stays = false
    return { accessToken, refreshToken: id }
  }

  function leave() {
    put("")
    own = ""
    stays = false
  }

  /** Completes a sign-out that got no answer, unless the cookie has a new owner. */
  async function finish(init: RequestInit & { signal: AbortSignal }, now: CookieSession | null) {
    if (!now || entry() !== "-" + now.id) return false
    await server.signOut(init)
    if (!init.signal.aborted) leave()
    return true
  }

  function lock<T>(run: (init: RequestInit & { signal: AbortSignal }) => Promise<T>, ms: number) {
    const turn = new AbortController()
    return locked(item, page, signal, () => run({
      credentials: "include", cache: "no-store", redirect: "error", signal: turn.signal
    }), ms, () => turn.abort())
  }

  function look() {
    const id = signedIn()
    if (entering || id === own) return
    own = id
    page.end("")
    if (id) follow(page)
  }

  const auth: Auth<Login> = {
    signIn(_, ...login) {
      own = ""
      const run = lock(async init => {
        connected()
        if (/^-./.test(entry())) {
          await server.refresh(init).then(now => finish(init, named(now))).catch(() => {})
          init.signal.throwIfAborted()
        }
        // Its cookie replaces the one before, whoever owns that. A refusal leaves it alone.
        const answer = named(await server.signIn(init, ...login))
        init.signal.throwIfAborted()
        if ("refused" in answer) return answer
        try { return enter(answer) } catch (error) {
          await server.signOut(init).catch(() => {})
          throw error
        }
      }, 15_000).finally(() => { if (entering === run) entering = undefined })
      entering = run
      return run as ReturnType<typeof auth.signIn>
    },

    /** `id` is the session of the connection, or `START`. */
    async refresh(_, token) {
      const id = token === START ? "" : token
      return (await lock(async init => {
        connected()
        const now = named(await server.refresh(init))
        if (init.signal.aborted || await finish(init, now) || now && entry() === "-") return
        if (now && (!id || now.id === id)) return enter(now)
        if (now) {
          // Somebody else signed in, for example on another site of this server.
          put("+" + now.id)
          return look()
        }
        const known = id || signedIn()
        leave()
        // A first visit has no session that could have ended.
        return known ? null : undefined
      }, 15_000))!
    },

    /** An old tab must not end the session of somebody who signed in later. */
    async signOut(_, id) {
      const mine = id === START ? own : id
      stays = true
      if (mine ? signedIn() === mine : !entry()) put("-" + mine)
      own = ""
      await lock(async init => {
        const now = named(await server.refresh(init))
        if (init.signal.aborted) return
        const later = signedIn()
        if (now && (mine ? now.id !== mine : later)) {
          stays = false
          put("+" + now.id)
          return look()
        }
        if (now) {
          put("-" + now.id)
          await server.signOut(init)
        }
        if (!init.signal.aborted) leave()
      }, 3000).catch(() => {})
    },

    kept: {
      async read() {
        if (entering) return null
        own = signedIn()
        return START
      },
      final: error => error === unfit,
      // The calls above change the cookie under the lock.
      async write() {},
      async remove() {
        if (stays) throw Error("The browser may still have the cookie of the sign-in")
      },
      share(_, shared) {
        page = shared
        watch(look, signal)
        channel?.addEventListener("message", ({ data }) => { unkept = data; look() }, { signal })
        signal.addEventListener("abort", () => channel?.close())
        return auth as Auth<any>
      },
    },
  }
  return auth
}
