// Gives a page the pictures that `decode` of the app reads, as files that the browser shows.
const whole = (value, most) => Number.isInteger(value) && value > 0 && value <= most;
async function picture(file) {
  const made = await decode(new Uint8Array(await file.arrayBuffer()));
  if (made == null) return null;
  const {width, height, data} = made, natural = made.natural ?? made;
  if (!whole(width, 8192) || !whole(height, 8192) || width * height > 16777216)
    throw Error("the decoder gave a picture of " + width + " by " + height + " pixels. It can have 16 megapixels and 8192 pixels on a side");
  if (!whole(natural.width, Infinity) || natural.width < width || !whole(natural.height, Infinity) || natural.height < height)
    throw Error("`natural` is the width and height of the original, which has at least the decoded pixels");
  if (natural.width * height !== natural.height * width)
    throw Error("the decoded picture must have the same aspect ratio as the original");
  const canvas = new OffscreenCanvas(width, height);
  if (made instanceof ImageBitmap) canvas.getContext("bitmaprenderer").transferFromImageBitmap(made);
  else {
    if (data?.length !== width * height * 4) throw Error("`data` needs four bytes for each of the " + width + " by " + height + " pixels");
    const pixels = new Uint8ClampedArray(data.buffer, data.byteOffset, data.length);
    canvas.getContext("2d").putImageData(new ImageData(pixels, width, height), 0, 0);
  }
  return {file: await canvas.convertToBlob(), width, original: natural.width};
}
onmessage = async ({data}) => {
  try { postMessage(await picture(data)); }
  catch (error) { postMessage({error: String(error?.message ?? error)}); }
};
