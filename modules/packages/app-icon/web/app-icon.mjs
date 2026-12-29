export function appIcon() {
  return { available: false, icon: null, icons: [] };
}

export function setAppIcon() {
  throw new Error("Alternate icons are unavailable on the web.");
}
