function fail(code, message) {
  throw Object.assign(new Error(message), {code});
}

async function cropPNG(file, {x, y, width, height}) {
  if (!file?.size || file.size > 50 * 1024 * 1024) {
    fail("InvalidStateError", "Choose a decodable picture up to 50 MiB.");
  }
  const bitmap = await createImageBitmap(file, {imageOrientation: "from-image"}).catch(() =>
    fail("InvalidStateError", "Choose a decodable picture up to 50 MiB."));
  try {
    const scale = Math.min(1, 4096 / Math.max(bitmap.width, bitmap.height));
    const w = Math.max(1, Math.round(bitmap.width * scale));
    const h = Math.max(1, Math.round(bitmap.height * scale));
    const right = x + width, bottom = y + height;
    if (!(x >= 0 && y >= 0 && right > x && bottom > y && right <= w && bottom <= h)) {
      fail("invalidArgument", "Choose a nonempty rectangle inside the upright picture.");
    }
    const left = Math.floor(x), top = Math.floor(y);
    const canvas = new OffscreenCanvas(Math.ceil(right) - left, Math.ceil(bottom) - top);
    canvas.getContext("2d").drawImage(bitmap, -left, -top, w, h);
    return await canvas.convertToBlob({type: "image/png"});
  } finally {
    bitmap.close();
  }
}

export function implementation(context) {
  const {crops} = context;
  let closed = false;
  return {
    async cropImage({image, crop}, signal) {
      let file = context.photo(image) ?? crops.get(image);
      if (!file && /^app:\/(data|cache)\//.test(image)) {
        const allowed = context.config.folders.some(path => image === path || image.startsWith(path + "/"));
        if (!allowed) fail("NotAllowedError", "Grant fs.read for this picture.");
        const app = await context.sources();
        file = await app?.__exactStoredFile?.(image);
      }
      if (!file) fail("NotFoundError", "Choose a picture that still exists.");
      const png = await cropPNG(file instanceof Blob ? file : new Blob([file]), crop);
      signal?.throwIfAborted();
      if (closed) fail("Cancelled", "The page has closed.");
      const path = `app:/tmp/picked/${crypto.randomUUID()}/crop.png`;
      crops.set(path, png);
      return path;
    },
    destroy() {
      closed = true;
      crops.clear();
    },
  };
}
