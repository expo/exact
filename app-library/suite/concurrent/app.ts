import { fetch } from "exact:http";

export const grants = "net.fetch https://api.example.test";

let bgValue = "idle";

export function fastCall(n: number): string {
  return "fast:" + n;
}

export function slowCall(kind: string): string {
  if (kind === "bad") {
    const err = new Error("bad call") as Error & { code?: string };
    err.code = "E_REFUSED";
    throw err;
  }
  return fetch("https://api.example.test/slow");
}

export function fanOut(count: number): string {
  const parts: string[] = [];
  for (let i = 0; i < count; i++) {
    const group = i < 17 ? 0 : i < 34 ? 1 : 2;
    parts.push(fetch("https://api.example.test/fan/" + group + "/" + i));
  }
  return count + ":" + parts[0] + ":" + parts[17] + ":" + parts[34];
}

export function startBg(): string {
  bgValue = fetch("https://api.example.test/bg", {
    method: "POST",
    body: JSON.stringify("audit"),
  });
  return "started";
}

export function bgState(_n: number): string {
  return bgValue;
}
