// The app of `the_convex_client_reconnects` in js/ibex/tests/actor_sockets.rs.
import { ConvexClient } from "convex/browser"
import { anyApi as api } from "convex/server"

export const grants = `net.websocket wss://a.example.test
clock
crypto.random`

let client: ConvexClient | undefined
let seen = "nothing"

export function watch(): string {
  if (!client) {
    client = new ConvexClient("https://a.example.test", { unsavedChangesWarning: false })
    client.onUpdate(api.widgets.list, {}, (value: unknown) => { seen = String(value) })
  }
  return seen
}

export async function send(): Promise<string> {
  if (!client) throw Error("Call watch first")
  await client.mutation(api.widgets.add, { body: "9" })
  await client.query(api.widgets.list, {}).catch(() => {})
  return seen
}
