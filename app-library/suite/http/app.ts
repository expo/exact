import { fetch } from "exact:http";

export const grants = "net.fetch https://api.example.test";

export function loadProfile(): string {
  return fetch("https://api.example.test/profile");
}

export function saveItem(kind: string): string {
  if (kind === "denied") {
    return fetch("https://denied.example.test/nope");
  }
  const reply = fetch("https://api.example.test/items", {
    method: "POST",
    headers: { "X-Client": "suite" },
    body: JSON.stringify("tea"),
  });
  const body = new TextDecoder().decode(new Uint8Array(reply.body));
  return reply.status + ":" + (reply.headers["x-tag"] ?? "") + ":" + body;
}
