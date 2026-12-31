import type { Kept } from "@exact/convex"

/** The page passes the lifetime of its actor to the module. */
declare const __exactLogin: { signal: AbortSignal }

/** Keeps a refresh token in localStorage. Use a distinct name for each app on the origin. */
export function keptInStorage(name: string): Kept {
  const item = "exact.convex " + name
  const { signal } = __exactLogin
  // The identifier changes on sign-in, never on rotation. An empty one means this tab alone.
  let own: string | undefined
  let last: string | undefined

  // A lock can pass to another tab before that tab sees the write in localStorage.
  // Publish the rotation number with the lock manager until the next write or retirement.
  let release: (() => void) | undefined
  signal.addEventListener("abort", () => release?.())

  function stored(): [string, string | undefined, number] {
    const value = localStorage.getItem(item) ?? ""
    const space = value.indexOf(" ")
    if (space < 0) return ["", undefined, 0]
    const [id, turn] = value.slice(0, space).split(".")
    return [id, value.slice(space + 1), Number(turn) || 0]
  }

  function remove() {
    release?.()
    if (own && stored()[0] === own) localStorage.removeItem(item)
  }

  async function caughtUp<T>(run: () => Promise<T>) {
    const { held = [] } = await navigator.locks.query()
    while (!signal.aborted) {
      let entry
      try { entry = stored() } catch { return run() }
      const [id, , turn] = entry
      const prefix = item + " " + id + "."
      const newer = held.some(({ name }) => name?.startsWith(prefix) && Number(name.slice(prefix.length)) > turn)
      if (!id || !newer) return run()
      await new Promise<void>(resolve => addEventListener("storage", () => resolve(), { once: true, signal }))
    }
  }

  async function locked<T>(run: () => Promise<T>): Promise<T | undefined> {
    if (signal.aborted) return
    if (!navigator.locks) return run()
    // An actor's pending requests may never settle after retirement. Release its lock too.
    let quit!: () => void
    const retired = new Promise<undefined>(resolve => { quit = () => resolve(undefined) })
    signal.addEventListener("abort", quit)
    try {
      return await navigator.locks.request(item, { signal }, () => Promise.race([caughtUp(run), retired]))
    } catch (error) {
      if (!signal.aborted) throw error
    } finally {
      signal.removeEventListener("abort", quit)
    }
  }

  return {
    async read() {
      const [id, token] = stored()
      own = id
      last = token
      return token ?? null
    },
    async remove() {
      own ??= stored()[0]
      remove()
      own = ""
      last = undefined
    },
    async write(token) {
      // The exchange has already saved a rotation before releasing its lock.
      if (signal.aborted || last === token) return
      const local = !own && last !== undefined
      last = token
      if (local) return
      const current = own && stored()
      if (current && current[0] !== own) return
      const turn = current ? current[2] + 1 : 0
      const id = own || crypto.getRandomValues(new Uint32Array(4)).join("-")
      const mark = id + "." + turn
      try {
        localStorage.setItem(item, mark + " " + token)
        own = id
      } catch (error) {
        // Never offer a spent token to the next tab.
        remove()
        own = ""
        throw error
      }
      if (!turn || !navigator.locks) return
      release?.()
      const held = new Promise<void>(resolve => { release = resolve })
      await new Promise<void>((ready, reject) => {
        void navigator.locks.request(item + " " + mark, { signal }, () => {
          ready()
          return held
        }).catch(reject)
      })
    },
    exchange({ api, refresh, revoke, end, within }) {
      let entering: Promise<boolean> | undefined
      let leaving: object | undefined
      let follows = false
      const look = () => {
        if (entering || leaving || signal.aborted) return
        let id: string
        try { [id] = stored() } catch { return }
        own ??= ""
        if (id === own) return
        release?.()
        end("", false)
        void api.resume().catch(() => {})
      }
      const follow = () => {
        if (follows) return
        follows = true
        addEventListener("storage", look, { signal })
        addEventListener("pageshow", look, { signal })
        look()
      }
      const store = this
      return {
        refresh(token) {
          const id = own
          return locked(async () => {
            if (leaving || own !== id) return
            if (id) {
              const [current, newest] = stored()
              if (current !== id || !newest) return
              token = newest
            }
            const next = await refresh(token)
            if (next && own === id) await store.write(next.refreshToken).catch(() => {})
            // A sign-out queued behind us needs the new token, but must not reopen the account.
            if (!leaving) return next
          })
        },
        api: {
          ...api,
          account() {
            follow()
            return api.account()
          },
          resume() {
            const run = api.resume()
            follow()
            return run
          },
          signIn(...login: Parameters<typeof api.signIn>) {
            leaving = undefined
            // A successful sign-in replaces the whole entry, even if removal failed.
            own = ""
            const run = entering = api.signIn(...login)
            follow()
            return run.finally(() => {
              if (entering !== run) return
              entering = undefined
              look()
            })
          },
          async signOut() {
            const request = leaving = {}
            let removal: Promise<void> | undefined
            const finish = () => {
              if (leaving !== request || removal) return removal
              end("", false)
              return removal = store.remove()
            }
            const work = locked(async () => {
              if (leaving !== request) return
              let token = last
              try {
                const [id, newest] = stored()
                own ??= id
                if (id && id === own) token = newest
              } catch {
                // Try the last known token. Removal reports inaccessible storage.
              }
              if (token) await revoke(token).catch(() => {})
              await finish()
            })
            try {
              // If the server never answers, still sign out locally. A failed removal rejects.
              await within(3000, work).catch(finish)
              return leaving !== request && await api.resume().catch(() => false)
            } finally {
              if (leaving === request) {
                leaving = undefined
                look()
              }
            }
          },
        },
      }
    },
  }
}
