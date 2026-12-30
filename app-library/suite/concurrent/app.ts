import { fetch } from "exact:http";

export const grants = "net.fetch https://api.example.test";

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
