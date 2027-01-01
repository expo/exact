/** A sign-in in a cookie that no script can read. The guide is docs/site/pages/typescript.md. */
import { type Auth, convexAccount, type Kept } from "@exact/convex"

/** The page passes the lifetime of its actor to the module. */
declare const __exactLogin: { signal: AbortSignal }

/** `id` names the session and is no secret. `accessToken` is the token for Convex. */
export type CookieSession = { accessToken: string; id: string }

/**
 * A server that keeps the session in an `HttpOnly` cookie. Give `init` to each `fetch`. It sends the
 * cookie, and it stops the request when the sign-in ends, so that no late reply changes the cookie.
 */
export interface CookieServer<Login extends unknown[]> {
  /** Resolves to `refused` only if the server has set no cookie. */
  signIn(init: RequestInit, ...login: Login): Promise<CookieSession | { refused: string }>
  /** Whose cookie it is. Resolves to null only if it has no session. A rejection is tried again. */
  refresh(init: RequestInit): Promise<CookieSession | null>
  /**
   * Resolves only once the server has said that the cookie has no session now, also if it had none
   * before. After a rejection the next start of the page tries again.
   */
  signOut(init: RequestInit): Promise<unknown>
}

/** Ends a `resume`. After every other error the package asks again. */
class Unfit extends Error {}

type Turn = RequestInit & { signal: AbortSignal }

/**
 * A client like that of `convexAccount` whose sign-in lives in a cookie. Use a distinct name for each
 * app on the origin.
 *
 * The entry in localStorage tells the other tabs who is signed in:
 *
 * - "+A": A is signed in.
 * - "-A": A has signed out, and the server has not confirmed it. The next start completes it, unless
 *   the cookie is somebody else's by then.
 * - "-": the same for whoever owns the cookie, because the page did not know who that is.
 * - none: nobody.
 *
 * No error and no `null` of `refresh` removes a "-". Only a `signOut` that resolves, a sign-in, or the
 * session of somebody other than A does.
 */
export function cookieAccount<Login extends unknown[]>(
  url: string | undefined, name: string, server: CookieServer<Login>
) {
  const item = "exact.convex " + name
  const { signal } = __exactLogin
  let page: Parameters<NonNullable<Kept["share"]>>[1]
  // The session that this page follows.
  let own = ""
  let entering: Promise<unknown> | undefined
  // The requests of this page that run or wait for the lock.
  let turn: AbortController | undefined
  let departing: Promise<unknown> | undefined
  // The entry if localStorage refuses it. Then only the channel has it for the other tabs.
  let unkept: string | undefined
  const channel = typeof BroadcastChannel === "undefined" ? undefined : new BroadcastChannel(item)
  // Why the last restore failed.
  let unfit: Unfit | undefined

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

  const unheard = () => new Unfit("This browser cannot write localStorage and has no BroadcastChannel, "
    + "so a sign-out would not reach the other tabs. `cookieAccount` needs one of them")

  /** Refuses a sign-in whose end would not reach the other tabs. */
  function connected() {
    if (channel) return
    // Without the space after "convex", so that it is no app's entry.
    const probe = "exact.convex-probe"
    try {
      localStorage.setItem(probe, "")
      localStorage.removeItem(probe)
    } catch { throw unheard() }
  }

  /** Sessions without an identifier would all look like the same person's. */
  function named<Answer extends CookieSession | { refused: string } | null>(answer: Answer): Answer {
    if (answer && !("refused" in answer) && (typeof answer.id !== "string" || !answer.id)) {
      throw new Unfit("The session of `cookieAccount` has no `id`. Better Auth puts it in the "
        + "`sessionId` claim of the token for Convex")
    }
    return answer
  }

  function enter({ accessToken, id }: CookieSession) {
    put("+" + id)
    // Storage can have room for the probe but not for the entry.
    if (unkept && !channel) {
      unkept = undefined
      throw unheard()
    }
    own = id
    return { accessToken, refreshToken: "+" + id }
  }

  function leave() {
    put("")
    own = ""
  }

  /** Completes the sign-out of the entry. Resolves to the cookie's owner if that is somebody else. */
  async function finish(init: Turn): Promise<CookieSession | undefined> {
    const id = entry().slice(1)
    if (id) {
      const now = named(await server.refresh(init))
      init.signal.throwIfAborted()
      if (now && now.id !== id) return now
    }
    await server.signOut(init)
    init.signal.throwIfAborted()
    leave()
  }

  /** Shows somebody who has signed in meanwhile, for example on another site of this server. */
  function turnTo({ id }: CookieSession) {
    put("+" + id)
    look()
  }

  /**
   * Runs the requests of one tab at a time. It gives up the lock when the sign-in or the actor ends,
   * or fails after `ms`, and aborts the requests then. A sign-out also aborts them, and the package
   * then ends what waits for them.
   */
  async function locked<T>(run: (init: Turn) => Promise<T>, ms = 15_000) {
    if (!navigator.locks) {
      throw new Unfit("This page has no Web Locks (`navigator.locks`), so two tabs could change the "
        + "cookie at once. `cookieAccount` needs them. Browsers have them on HTTPS and localhost")
    }
    const mine = turn = new AbortController()
    const init: Turn = {
      credentials: "include", cache: "no-store", redirect: "error", signal: mine.signal,
    }
    const over = new Promise<undefined>(resolve => {
      mine.signal.addEventListener("abort", () => resolve(undefined))
    })
    const quit = () => mine.abort()
    signal.addEventListener("abort", quit)
    const take = async () =>
      mine.signal.aborted ? undefined : Promise.race([run(init), over])
    const work = page.until(navigator.locks.request(item, take)
      // The package would take an answer for the end of the session.
      .then(answer => mine.signal.aborted ? new Promise<never>(() => {}) : answer))
    try { return await page.within(ms, work) } finally {
      quit()
      signal.removeEventListener("abort", quit)
    }
  }

  /** Follows a sign-in or a sign-out of another tab, or of the client before a reset. */
  function look() {
    const id = signedIn()
    if (entering || id === own) return
    own = id
    page.end("")
    // The first call can still return what `end` cancelled.
    if (id) void page.resume().then(signedIn => signedIn || page.resume()).catch(() => {})
  }

  /**
   * Signs out the person of this page. During a sign-in, or if the page knows nobody, that is
   * whoever owns the cookie. The entry has the sign-out before anything else happens.
   */
  async function depart() {
    const text = entry(), person = entering ? "" : own || text.slice(1)
    // An entry of somebody who has signed in since stays.
    if (entering || !text || text === "+" + person) put("-" + person)
    own = ""
    turn?.abort()
    // The package now ends what waits for the sign-in before.
    await null
    await locked(async init => {
      // A tab that had not heard of the sign-out can have written its answer since.
      if (person && signedIn() === person) put("-" + person)
      if (entry()[0] !== "-") return look()
      const now = await finish(init)
      if (now) turnTo(now)
    }, 3000)
  }

  const auth: Auth<Login> = {
    signIn(_, ...login) {
      own = ""
      const run = locked(async init => {
        connected()
        if (entry()[0] === "-") await finish(init).catch(() => {})
        init.signal.throwIfAborted()
        // Its cookie replaces the one before, whoever owns that. A refusal leaves it alone.
        const answer = await server.signIn(init, ...login)
        init.signal.throwIfAborted()
        if ("refused" in answer) return answer
        try { return enter(named(answer)) } catch (error) {
          put("-")
          await finish(init).catch(() => {})
          throw error
        }
      }).finally(() => { if (entering === run) entering = undefined })
      entering = run
      return run as ReturnType<typeof auth.signIn>
    },

    async refresh(_, token) {
      const connection = token[0] === "+"
      return (await locked(async init => {
        connected()
        const left = entry()[0] === "-"
        // The person can sign in meanwhile, so a `resume` does not wait for it.
        const now = left ? await finish(init).catch(error => {
          throw new Unfit("An earlier sign-out is not finished. " + error)
        }) : named(await server.refresh(init))
        init.signal.throwIfAborted()
        // Another tab has signed out since and waits for the lock.
        if (!left && entry()[0] === "-") return
        if (!now) {
          // A first visit has no session that could have ended.
          const known = !left && (connection || signedIn())
          leave()
          return known ? null : undefined
        }
        if (connection && "+" + now.id !== token) return turnTo(now)
        return enter(now)
      }).catch(error => {
        // The package asks again after a rejection.
        if (!(error instanceof Unfit)) throw error
        unfit = error
      }))!
    },

    signOut: async () => departing,
  }

  const client = convexAccount(url, auth, {
    async read() {
      unfit = undefined
      if (entering) return null
      own = signedIn()
      return "?"
    },
    // The calls above change the cookie under the lock.
    async write() {},
    async remove() {
      await departing
      if (entry()[0] === "-") throw Error("The browser may still have the cookie of the sign-in")
    },
    share(_, shared) {
      page = shared
      addEventListener("storage", look, { signal })
      addEventListener("pageshow", look, { signal })
      channel?.addEventListener("message", ({ data }) => { unkept = data; look() }, { signal })
      signal.addEventListener("abort", () => channel?.close())
      // A reset asks a new client for `account` again, but not for a `resume` that has answered.
      queueMicrotask(look)
      return auth as Auth<any>
    },
  })
  return {
    ...client,
    /** As that of `convexAccount`. Rejects if this page cannot keep a sign-in. */
    async resume() {
      const signedIn = await client.resume()
      if (!signedIn && unfit) throw unfit
      return signedIn
    },
    /** As that of `convexAccount`. Rejects until the server says that the session has ended. */
    signOut() {
      departing ??= depart().catch(() => {}).finally(() => { departing = undefined })
      return client.signOut()
    },
  }
}
