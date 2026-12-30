export function saveItem(item: string): string {
  if (item === "bad") {
    const err = new Error("bad item") as Error & { code?: string };
    err.code = "E_REFUSED";
    throw err;
  }
  return "saved:" + item;
}
