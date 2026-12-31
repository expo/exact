export function greet(key: string): string {
  if (key === "bad") {
    const err = new Error("bad key") as Error & { code?: string };
    err.code = "E_REFUSED";
    throw err;
  }
  return "hello:" + key;
}
