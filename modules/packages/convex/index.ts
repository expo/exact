/** Convex in a session actor. The guide is docs/site/pages/typescript.md, "Use Convex". */
import { ConvexClient, type ConvexClientOptions } from "convex/browser"
import type { FunctionArgs, FunctionReference, FunctionReturnType } from "convex/server"

type Query = FunctionReference<"query">
type Mutation = FunctionReference<"mutation">
type Action = FunctionReference<"action">

/** `code` and `reason` say why the connection closed. They are 0 and "" once it is open again. */
export type Connection = { open: boolean; code: number; reason: string }

/** `refused` is why nobody is signed in: a word of the server, `SESSION_ENDED` or `TOKEN_REFUSED`. */
export type Account = { signedIn: boolean; refused: string }

export type Tokens = { accessToken: string; refreshToken: string }

export type Mutate = <M extends Mutation>(
  mutation: M, args: FunctionArgs<M>
) => Promise<FunctionReturnType<M>>

/** How a server signs people in. `mutate` calls the deployment before anyone is signed in. */
export interface Auth<Login extends unknown[]> {
  signIn(mutate: Mutate, ...login: Login): Promise<Tokens | { refused: string }>
  /** Resolves to null if the session ended. A rejection is tried again later. */
  refresh(mutate: Mutate, refreshToken: string): Promise<Tokens | null>
  signOut(mutate: Mutate, refreshToken: string): Promise<unknown>
}

/** Where the refresh token stays between launches. */
export interface Kept {
  read(): Promise<string | null>
  write(refreshToken: string): Promise<void>
  remove(): Promise<void>
  /**
   * The error of a sign-out that leaves the server's session cookie. Only the server can remove it,
   * even before the client connects.
   */
  readonly cookie?: string
  /** Runs `exchange` with the newest token, while no other tab does. Without a token, it does not. */
  alone?<T>(refreshToken: string, exchange: (newest: string) => Promise<T>): Promise<T | undefined>
  /** Returns `account` with the sign-in of the other tabs. `end` ends the one that it has. */
  share?<A extends Shared>(account: A, end: (refused: string) => void): A
}

interface Shared {
  account(): AsyncIterator<Account>
  resume(): Promise<boolean>
  // Each account has its own arguments.
  signIn(...login: any[]): Promise<boolean>
}

const CLOSED: Connection = { open: false, code: 0, reason: "" }
/** The listener for unsaved changes would outlive the actor. */
const OPTIONS: ConvexClientOptions = { unsavedChangesWarning: false }

/** An iterator over the newest value that `start` pushes. `start` returns how to stop. */
function newest<T>(
  start: (push: (value: T) => void, fail: (error: Error) => void) => () => void
): AsyncIterator<T> {
  let latest: { value: T } | undefined
  let failure: Error | undefined
  let closed = false
  let wake: (() => void) | undefined
  const stop = start(
    value => { latest = { value }; wake?.() },
    error => { failure = error; wake?.() })
  return {
    async next(): Promise<IteratorResult<T>> {
      while (!closed && !failure && !latest) {
        await new Promise<void>(resolve => { wake = resolve })
      }
      wake = undefined
      if (closed) return { done: true, value: undefined }
      if (failure) throw failure
      const { value } = latest!
      latest = undefined
      return { done: false, value }
    },
    async return() {
      closed = true
      stop()
      wake?.()
      return { done: true, value: undefined }
    }
  }
}

function watched<T extends object>(value: T) {
  const watchers = new Set<(value: T) => void>()
  return {
    set(next: T) {
      if (JSON.stringify(next) === JSON.stringify(value)) return
      value = next
      for (const push of watchers) push(value)
    },
    watch: () => newest<T>(push => {
      watchers.add(push)
      push(value)
      return () => { watchers.delete(push) }
    }),
  }
}

function deployment(url: string | undefined): string {
  if (!url) throw Error("Pass the URL of your Convex deployment, for example from CONVEX_URL in `env` of app.json")
  return url
}

function open(url: string, tell: (connection: Connection) => void, options?: ConvexClientOptions) {
  let last: WebSocket | undefined
  const client = new ConvexClient(url, {
    ...OPTIONS,
    ...options,
    webSocketConstructor: class extends WebSocket {
      constructor(address: string | URL, protocols?: string | string[]) {
        super(address, protocols)
        last = this
        const live = () => last === this && !client.closed
        this.addEventListener("open", () => {
          if (live()) tell({ open: true, code: 0, reason: "" })
        })
        this.addEventListener("close", ({ code, reason }) => {
          // The client closes with 1000 itself, for example to replace a refused token.
          if (live()) tell(code === 1000 ? CLOSED : { open: false, code, reason })
        })
      }
    },
  })
  return client
}

/** `until` resolves to undefined if the client closes before the answer. */
function calls(
  current: () => ConvexClient,
  until: <T>(answer: Promise<T>) => Promise<T | undefined>
) {
  // The queries on screen, with their client. The app can still read a list of an earlier sign-in.
  const shown = new Set<{ client: ConvexClient; query: Query; args: FunctionArgs<Query> }>()

  async function during<T>(answer: Promise<T>): Promise<T> {
    const done = await until(answer.then(value => ({ value })))
    if (!done) throw Error("Signed out")
    return done.value
  }

  /** Keeps the answer of a query live. `show` turns it into the shape of the resource. */
  function live<Q extends Query>(
    query: Q, args: FunctionArgs<Q>
  ): AsyncIterator<FunctionReturnType<Q>>
  function live<Q extends Query, T>(
    query: Q, args: FunctionArgs<Q>, show: (answer: FunctionReturnType<Q>) => T
  ): AsyncIterator<T>
  function live(
    query: Query, args: FunctionArgs<Query>, show = (answer: unknown) => answer
  ): AsyncIterator<unknown> {
    const client = current()
    const entry = { client, query, args }
    return newest<unknown>((push, fail) => {
      const stop = client.onUpdate(query, args, answer => {
        try { push(show(answer)) }
        catch (error) { fail(error as Error) }
      }, fail)
      shown.add(entry)
      return () => {
        shown.delete(entry)
        stop()
      }
    })
  }

  return {
    live,

    /** Asks a query once. */
    query<Q extends Query>(query: Q, args: FunctionArgs<Q>): Promise<FunctionReturnType<Q>> {
      return during(current().query(query, args))
    },

    /** Resolves once the live queries on screen show the write. */
    async mutation<M extends Mutation>(
      mutation: M, args: FunctionArgs<M>
    ): Promise<FunctionReturnType<M>> {
      const client = current()
      return during(client.mutation(mutation, args).then(async result => {
        // After a reconnect with a token, the client can end a mutation before any query has its
        // answer. It holds the others already. A failed query does not undo the write.
        await Promise.all([...shown].filter(entry => entry.client === client)
          .map(({ query, args }) => client.query(query, args).catch(() => {})))
        return result
      }))
    },

    action<A extends Action>(action: A, args: FunctionArgs<A>): Promise<FunctionReturnType<A>> {
      return during(current().action(action, args))
    },
  }
}

/** A client without a sign-in. It connects at the first call. */
export function convex(url: string | undefined) {
  const address = deployment(url)
  const connection = watched(CLOSED)
  let client: ConvexClient | undefined
  return {
    ...calls(() => client ??= open(address, connection.set), answer => answer),
    connection: connection.watch,
  }
}

/** Rejects after `ms` without an answer. The client itself keeps trying. */
async function within<T>(ms: number, answer: Promise<T>): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(Error("The server did not answer")), ms)
  })
  try {
    return await Promise.race([answer, late])
  } finally {
    clearTimeout(timer)
  }
}

/**
 * A client that connects when someone signs in and sends their token on each connection.
 * No answer or error of it has a token.
 */
export function convexAccount<Login extends unknown[]>(
  url: string | undefined, auth: Auth<Login>, kept?: Kept
) {
  const address = deployment(url)
  const connection = watched(CLOSED)
  const account = watched<Account>({ signedIn: false, refused: "" })
  // What waits for a server, to end with the sign-in.
  const waiting = new Set<() => void>()
  let client: ConvexClient | undefined
  // Whether the sign-in that runs or ran last succeeded.
  let accepted: Promise<boolean> | undefined
  let tokens: Tokens | undefined
  let renewal: Promise<void> | undefined
  let resuming: Promise<boolean> | undefined
  // How many sign-ins have ended. An answer to an earlier one is dropped.
  let ended = 0

  function until<T>(answer: Promise<T>): Promise<T | undefined> {
    return new Promise((resolve, reject) => {
      const quit = () => resolve(undefined)
      waiting.add(quit)
      void answer.then(resolve, reject).then(() => waiting.delete(quit))
    })
  }

  /** A device that cannot keep the token asks for the sign-in after the next launch. */
  function keep(next?: Tokens) {
    return (next ? kept?.write(next.refreshToken) : kept?.remove())?.catch(() => {})
  }

  /** Runs on a connection of its own, because the client's waits for the token. */
  async function apart<T>(run: (mutate: Mutate) => Promise<T>): Promise<T | undefined> {
    let door: ConvexClient | undefined
    try {
      return await until(run((mutation, args) => {
        door ??= new ConvexClient(address, OPTIONS)
        return door.mutation(mutation, args)
      }))
    } finally {
      // Do not wait: a connection that is still opening closes only once it has opened or failed.
      void door?.close()
    }
  }

  /** Resolves to undefined if the sign-in ends first. */
  async function exchange(refreshToken: string): Promise<Tokens | null | undefined> {
    const started = ended
    const once = async (newest: string) => {
      if (ended !== started) return
      const next = await apart(mutate => auth.refresh(mutate, newest))
      if (ended !== started) return
      // Before another tab can exchange it.
      if (next) await keep(next)
      return next
    }
    for (let wait = 1000; ; wait = Math.min(wait * 2, 30_000)) {
      try {
        return await (kept?.alone ? until(kept.alone(refreshToken, once)) : once(refreshToken))
      } catch {
        let timer: ReturnType<typeof setTimeout> | undefined
        const waited = new Promise<true>(resolve => {
          timer = setTimeout(() => resolve(true), wait)
        })
        if (!await until(waited)) {
          clearTimeout(timer)
          return
        }
      }
    }
  }

  /**
   * Two calls share an exchange, because a server can end a session whose token is used twice.
   * `resume` shares its own for the same reason.
   */
  function renew(last: Tokens): Promise<void> {
    return renewal ??= exchange(last.refreshToken).then(next => {
      renewal = undefined
      // A sign-out can happen during the wait. If it was in another tab, `kept` will say so.
      if (tokens !== last || next === undefined) return
      tokens = next ?? undefined
      if (!next) keep()
    })
  }

  function end(refused: string, forget = true) {
    ended++
    void client?.close()
    client = tokens = accepted = resuming = undefined
    if (forget) void keep()
    for (const quit of waiting) quit()
    waiting.clear()
    connection.set(CLOSED)
    account.set({ signedIn: false, refused })
  }

  function connect(first: Tokens): Promise<boolean> {
    tokens = first
    // With `expectAuth`, convex 1.51.0 can leave out the message that starts the session.
    const next = client = open(address, connection.set, { initialAuthTokenReuse: true })
    return accepted = until(new Promise<boolean>(resolve => {
      next.setAuth(async ({ forceRefreshToken }) => {
        if (forceRefreshToken && tokens) await renew(tokens)
        return tokens?.accessToken
      }, signedIn => {
        if (next !== client) return
        if (signedIn) account.set({ signedIn, refused: "" })
        else end(tokens ? "TOKEN_REFUSED" : "SESSION_ENDED")
        resolve(signedIn)
      })
    })).then(signedIn => signedIn ?? false)
  }

  async function enter(login: Login): Promise<boolean> {
    const answer = await apart(mutate => within(15_000, auth.signIn(mutate, ...login)))
    if (!answer) return false
    if ("refused" in answer) {
      account.set({ signedIn: false, refused: answer.refused })
      return false
    }
    keep(answer)
    return connect(answer)
  }

  async function restore(): Promise<boolean> {
    if (accepted) return accepted.catch(() => false)
    // If the device cannot read the token, ask for the sign-in.
    const refreshToken = kept && await until(kept.read().catch(() => null))
    if (!refreshToken) return false
    const started = ended
    const next = await exchange(refreshToken)
    if (ended !== started) return false
    if (next) return connect(next)
    if (next === null) end("SESSION_ENDED")
    return false
  }

  const api = {
    ...calls(() => {
      if (!client) throw Error("Sign in first")
      return client
    }, until),
    connection: connection.watch,
    account: account.watch,

    /** Signs in with the token of an earlier launch, once there is a network. */
    resume(): Promise<boolean> {
      if (resuming) return resuming
      const run = restore().finally(() => { if (resuming === run) resuming = undefined })
      return resuming = run
    },

    /** Resolves to whether someone is signed in. Rejects without an answer for 15 seconds. */
    signIn(...login: Login): Promise<boolean> {
      end("")
      return accepted = enter(login)
    },

    /**
     * Rejects if the device may still keep the token. Resolves to true if someone signs in while
     * it waits for the server.
     */
    async signOut(): Promise<boolean> {
      const started = ended
      const last = tokens?.refreshToken ?? ""
      const revoke = (mutate: Mutate) => {
        const leave = (token: string) => auth.signOut(mutate, token)
        // Another tab can have exchanged this token.
        const answer = kept?.alone?.(last, async newest => {
          if (ended === started) await until(leave(newest))
        }) ?? leave(last)
        return within(3000, answer).then(() => true, () => false)
      }
      const revoked = client && tokens ? await revoke(client.mutation.bind(client))
        : !kept?.cookie || await apart(revoke)
      if (ended === started) {
        end("", false)
        await kept?.remove()
      } else if (await (accepted ?? resuming)?.catch(() => false)) {
        return true
      }
      if (kept?.cookie && !revoked) throw Error(kept.cookie)
      return false
    },
  }
  return kept?.share?.(api, end) ?? api
}

/** The build wraps the actor of a page in a function with this argument. */
declare const __exactLogin: { signal: AbortSignal }

/** `own` marks the sign-in that this tab follows, in front of its token. */
function inPage(name: string, cookie: boolean): Kept {
  const item = "exact.convex " + name
  // Undefined until this tab has looked.
  let own: string | undefined

  function stored(): [string, string?] {
    const entry = localStorage.getItem(item) ?? ""
    const space = entry.indexOf(" ")
    return space < 0 ? [""] : [entry.slice(0, space), entry.slice(space + 1)]
  }

  async function remove() {
    try {
      own ??= stored()[0]
      if (own && stored()[0] === own) localStorage.removeItem(item)
    } catch (error) {
      // A cookie's mark alone cannot restore a session that the server ended.
      if (!cookie) throw error
    }
    own = ""
  }

  return {
    cookie: cookie ? "The server did not end the session of the cookie" : undefined,
    remove,
    async read() {
      const [id, token] = stored()
      own = id
      return token ?? null
    },
    async write(refreshToken) {
      // Another tab has signed in or out, and `changed` will say so.
      if (__exactLogin.signal.aborted || (own && stored()[0] !== own)) return
      const id = own || Math.random().toString(36)
      try {
        localStorage.setItem(item, `${id} ${cookie ? "cookie" : refreshToken}`)
      } catch (error) {
        // No other tab can use the token we just exchanged.
        await remove()
        throw error
      }
      own = id
    },
    // The server reads its cookie itself, which is always the newest.
    alone: cookie ? undefined : async <T>(refreshToken: string, exchange: (newest: string) => Promise<T>) => {
      const { signal } = __exactLogin
      if (signal.aborted) return
      const run = async () => {
        if (!own) return exchange(refreshToken)
        const [id, token] = stored()
        if (id === own && token) return exchange(token)
      }
      // Only a secure context has locks.
      if (!navigator.locks) return run()
      // Nothing settles in an actor after its end, and the lock would stay.
      let quit!: () => void
      const retired = new Promise<undefined>(resolve => { quit = () => resolve(undefined) })
      signal.addEventListener("abort", quit)
      try {
        return await navigator.locks.request(item, { signal }, () => Promise.race([run(), retired]))
      } catch (error) {
        // A queued request rejects on retirement. Only a live actor can retry.
        if (!signal.aborted) throw error
      } finally {
        signal.removeEventListener("abort", quit)
      }
    },
    share(account, end) {
      // A sign-in of this tab replaces that of the others, or follows it if it fails.
      let entering: Promise<boolean> | undefined
      let follows = false
      const look = () => {
        if (entering) return
        let id: string
        try { [id] = stored() } catch { return }
        own ??= ""
        if (id === own) return
        end("")
        // The page can be on its way out, and then nobody waits for the answer.
        void account.resume().catch(() => {})
      }
      const follow = () => {
        if (!follows) {
          follows = true
          const { signal } = __exactLogin
          addEventListener("storage", look, { signal })
          // A page that the browser kept for a return has missed the events.
          addEventListener("pageshow", look, { signal })
        }
        // A navigation reset starts a new actor, which finds the sign-in here.
        look()
      }
      return {
        ...account,
        account() {
          follow()
          return account.account()
        },
        resume() {
          const run = account.resume()
          follow()
          return run
        },
        signIn(...login) {
          const run = entering = account.signIn(...login)
          follow()
          return run.finally(() => {
            if (entering !== run) return
            entering = undefined
            look()
          })
        },
      }
    },
  }
}

/**
 * Keeps a sign-in on the web whose server holds the session in an `HttpOnly` cookie. The page
 * stores only that there is one, for its tabs. `name` is unique on the origin.
 */
export function keptInCookie(name: string): Kept {
  return inPage(name, true)
}

/** Keeps the refresh token in the page's `localStorage`, where every script of the origin can read it. */
export function keptInStorage(name: string): Kept {
  return inPage(name, false)
}

type Exposed<Args extends Record<string, unknown>, Answer> =
  FunctionReference<"mutation", "public", Args, Answer>

/** The name and password of Convex Auth 2.1, from the functions that `convex/auth.ts` exports. */
export function convexAuth(functions: {
  signInWithUsernamePassword: Exposed<
    { username: string; password: string },
    { status: "complete"; tokens: Tokens } | { status: "error"; userError: { error: string } }>
  refreshSession: Exposed<
    { refreshToken: string }, { kind: "rotated"; tokens: Tokens } | { kind: "noSession" }>
  signOut: Exposed<{ refreshToken: string }, unknown>
}): Auth<[username: string, password: string]> {
  return {
    async signIn(mutate, username, password) {
      const answer = await mutate(functions.signInWithUsernamePassword, { username, password })
      return answer.status === "error" ? { refused: answer.userError.error } : answer.tokens
    },
    async refresh(mutate, refreshToken) {
      // The client waits for the network itself, so a rejection is the answer of the function.
      const answer = await mutate(functions.refreshSession, { refreshToken }).catch(() => undefined)
      return answer?.kind === "rotated" ? answer.tokens : null
    },
    signOut: (mutate, refreshToken) => mutate(functions.signOut, { refreshToken }),
  }
}
