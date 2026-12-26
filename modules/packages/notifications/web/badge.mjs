// The number on the icon of an installed web app: https://www.w3.org/TR/badging/

async function write(name, ...count) {
  if (!navigator[name]) {
    throw Object.assign(Error("Unavailable: This browser shows no badge on an app's icon"), {code: "Unavailable"});
  }
  try {
    await navigator[name](...count);
  } catch (error) {
    if (error.name !== "NotAllowedError") throw error;
    throw Object.assign(Error(`PermissionDenied: ${error.message}`), {code: "PermissionDenied"});
  }
}

export const implementation = () => ({
  setAppBadge: ({count}) => write("setAppBadge", count),
  clearAppBadge: () => write("clearAppBadge"),
});
