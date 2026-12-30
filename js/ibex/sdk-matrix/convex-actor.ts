// The app of `the_convex_client_reconnects` in js/ibex/tests/actor_sockets.rs.
import { convex } from "@exact/convex"
import { anyApi as api } from "convex/server"

export const grants = `net.websocket wss://a.example.test
clock
crypto.random`

const client = convex(import.meta.env.CONVEX_URL)
let list: AsyncIterator<unknown> | undefined
let seen = "nothing"

export function watch(): string {
  list ??= client.live(api.widgets.list, {}, value => { seen = String(value) })
  return seen
}

export async function send(): Promise<string> {
  await client.mutation(api.widgets.add, { body: "9" })
  const shown = seen
  return `${shown},${await client.query(api.widgets.list, {})}`
}

export async function act(): Promise<string> {
  return client.action(api.widgets.act, {})
}
