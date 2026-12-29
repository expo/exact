export function implementation({root}) {
  const doc = root.ownerDocument;
  return {
    appIcon() {
      return { available: false, icon: null, icons: [] };
    },
    setAppIcon() {
      if (doc.hidden || doc.defaultView.navigator.userActivation?.isActive === false) {
        throw new Error("Presentation needs a foreground user action");
      }
      throw new Error("Alternate icons are unavailable on the web.");
    },
  };
}
