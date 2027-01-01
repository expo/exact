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
  signIn(init: RequestInit, ...login: Login): Promise<CookieSession | { refused: string }>
  /** Whose cookie it is. Resolves to null if nobody's. A rejection is tried again later. */
  refresh(init: RequestInit): Promise<CookieSession | null>
  /** Ends the session and removes the cookie. */
  signOut(init: RequestInit): Promise<unknown>
}

/** Why this page cannot keep a sign-in, however often it asks. */
class Unfit extends Error {}

type Turn = RequestInit & { signal: AbortSignal }

/**
 * A client like that of `convexAccount` whose sign-in lives in a cookie. Use a distinct name for each
 * app on the origin.
 *
 * The entry in localStorage tells the other tabs who is signed in:
 *
 * - "+A": A is signed in.
 * - "-A": A has signed out, and the cookie still waits for it. The next start completes it if the
 *   cookie is A's.
 * - "-": somebody has signed out before the server said whose cookie it is. It can be a newer
 *   person's since, so the page neither ends nor shows its session.
 * - none: nobody.
 *
 * For the package, the refresh token of a connection is "+A". That of a restore is "?A", with the A
 * of its entry, or "?". So a sign-out knows whom it is about, however long it waits.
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

  /** Completes a sign-out of the cookie's owner. Resolves to false if none waits. */
  async function finish(init: Turn, now: CookieSession) {
    if (entry() !== "-" + now.id) return false
    await server.signOut(init)
    if (!init.signal.aborted) leave()
    return true
  }

  /** Shows somebody who has signed in meanwhile, for example on another site of this server. */
  function turnTo({ id }: CookieSession) {
    put("+" + id)
    look()
  }

  /**
   * Runs the requests of one tab at a time. It gives up the lock when the sign-in or the actor ends,
   * or fails after `ms`, and aborts the requests then.
   */
  async function locked<T>(run: (init: Turn) => Promise<T>, ms = 15_000) {
    const turn = new AbortController()
    const init: Turn = {
      credentials: "include", cache: "no-store", redirect: "error", signal: turn.signal,
    }
    const over = new Promise<undefined>(resolve => {
      turn.signal.addEventListener("abort", () => resolve(undefined))
    })
    const quit = () => turn.abort()
    signal.addEventListener("abort", quit)
    const take = async () =>
      turn.signal.aborted ? undefined : Promise.race([run(init), over])
    const work = page.until((navigator.locks ? navigator.locks.request(item, take) : take())
      // The client of an ended actor would take an answer for the end of the session.
      .then(answer => signal.aborted ? new Promise<never>(() => {}) : answer))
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

  const auth: Auth<Login> = {
    signIn(_, ...login) {
      own = ""
      const run = locked(async init => {
        connected()
        if (/^-./.test(entry())) {
          await server.refresh(init).then(now => named(now) && finish(init, now!)).catch(() => {})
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
      }).finally(() => { if (entering === run) entering = undefined })
      entering = run
      return run as ReturnType<typeof auth.signIn>
    },

    async refresh(_, token) {
      const connection = token[0] === "+"
      return (await locked(async init => {
        connected()
        const now = named(await server.refresh(init))
        if (init.signal.aborted) return
        if (!now) {
          const known = connection || signedIn()
          leave()
          // A first visit has no session that could have ended.
          return known ? null : undefined
        }
        if (await finish(init, now) || entry() === "-") return
        if (connection && "+" + now.id !== token) return turnTo(now)
        return enter(now)
      }).catch(error => {
        // The package asks again after a rejection.
        if (!(error instanceof Unfit)) throw error
        unfit = error
      }))!
    },

    async signOut(_, token) {
      const mine = token.slice(1), was = entry()
      if (!was || was === "+" + mine) put("-" + mine)
      own = ""
      await locked(async init => {
        const now = named(await server.refresh(init))
        if (init.signal.aborted) return
        if (!now) return leave()
        // A restore without an entry is about whoever owns the cookie.
        if (now.id === mine || !mine && !was && entry() === "-") put("-" + now.id)
        // The cookie can be that of a newer person.
        if (!await finish(init, now) && entry() !== "-") turnTo(now)
      }, 3000).catch(() => {})
    },
  }

  const client = convexAccount(url, auth, {
    async read() {
      unfit = undefined
      if (entering) return null
      own = signedIn()
      return "?" + entry().slice(1)
    },
    // The calls above change the cookie under the lock.
    async write() {},
    async remove() {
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
  }
}
