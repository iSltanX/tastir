// A small PNG reader and a pixel comparison: enough for the screenshots the probe writes
// (Chromium: 8-bit, RGB or RGBA, not interlaced), with no dependency (node:zlib inflates).
// Anything else is refused with its reason, never read approximately.

import { inflateSync } from 'node:zlib';

export type Image = { width: number; height: number; channels: number; data: Uint8Array };

const SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
const CHANNELS: Record<number, number> = { 0: 1, 2: 3, 4: 2, 6: 4 }; // grey, RGB, grey+alpha, RGBA

export class PngError extends Error {}

function paeth(a: number, b: number, c: number): number {
  const p = a + b - c;
  const pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c);
  return pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
}

/** Decode an 8-bit, non-interlaced PNG of colour type 0, 2, 4 or 6. */
export function decodePng(bytes: Uint8Array): Image {
  const buf = Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (buf.length < 8 || SIGNATURE.some((b, i) => buf[i] !== b)) throw new PngError('not a PNG file');
  let pos = 8;
  let width = 0, height = 0, channels = 0;
  const idat: Buffer[] = [];
  let ended = false;
  while (pos + 8 <= buf.length) {
    const len = buf.readUInt32BE(pos);
    const type = buf.toString('latin1', pos + 4, pos + 8);
    const body = buf.subarray(pos + 8, pos + 8 + len);
    if (body.length !== len) throw new PngError(`chunk ${type} is truncated`);
    pos += 12 + len; // length, type, body, CRC
    if (type === 'IHDR') {
      width = body.readUInt32BE(0);
      height = body.readUInt32BE(4);
      const depth = body[8], colour = body[9], interlace = body[12];
      if (depth !== 8) throw new PngError(`bit depth ${depth} is not supported (8 only)`);
      if (!(colour in CHANNELS)) throw new PngError(`colour type ${colour} is not supported (0, 2, 4, 6)`);
      if (interlace !== 0) throw new PngError('interlaced PNG is not supported');
      channels = CHANNELS[colour];
    } else if (type === 'IDAT') idat.push(body);
    else if (type === 'IEND') { ended = true; break; }
  }
  if (!channels) throw new PngError('no IHDR chunk');
  if (!ended) throw new PngError('no IEND chunk');
  const raw = inflateSync(Buffer.concat(idat));
  const stride = width * channels;
  if (raw.length !== height * (stride + 1)) throw new PngError(`image data has ${raw.length} bytes, expected ${height * (stride + 1)}`);
  const data = new Uint8Array(height * stride);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    const src = y * (stride + 1) + 1;
    const row = y * stride;
    for (let x = 0; x < stride; x++) {
      const v = raw[src + x];
      const a = x >= channels ? data[row + x - channels] : 0;
      const b = y > 0 ? data[row - stride + x] : 0;
      const c = x >= channels && y > 0 ? data[row - stride + x - channels] : 0;
      let out: number;
      switch (filter) {
        case 0: out = v; break;
        case 1: out = v + a; break;
        case 2: out = v + b; break;
        case 3: out = v + ((a + b) >> 1); break;
        case 4: out = v + paeth(a, b, c); break;
        default: throw new PngError(`row ${y}: unknown filter ${filter}`);
      }
      data[row + x] = out & 0xff;
    }
  }
  return { width, height, channels, data };
}

/** The pixel at index `i` as RGBA (grey expands to RGB, a missing alpha is opaque). */
function rgba(img: Image, i: number): [number, number, number, number] {
  const d = img.data, o = i * img.channels;
  switch (img.channels) {
    case 1: return [d[o], d[o], d[o], 255];
    case 2: return [d[o], d[o], d[o], d[o + 1]];
    case 3: return [d[o], d[o + 1], d[o + 2], 255];
    default: return [d[o], d[o + 1], d[o + 2], d[o + 3]];
  }
}

export type PixelDiff = {
  width: number;
  height: number;
  total_pixels: number;
  /** Pixels whose RGBA value differs in any channel, by any amount (no threshold). */
  different_pixels: number;
  /** Bounding box of the differing pixels `[x0, y0, x1, y1)`, in device pixels, or null. */
  bounds: [number, number, number, number] | null;
};

/** Count the pixels that differ between two images of the same size (exact comparison). */
export function pixelDiff(a: Image, b: Image): PixelDiff {
  if (a.width !== b.width || a.height !== b.height) {
    throw new PngError(`the images differ in size: ${a.width}x${a.height} and ${b.width}x${b.height}`);
  }
  let n = 0, x0 = Infinity, y0 = Infinity, x1 = -1, y1 = -1;
  for (let y = 0; y < a.height; y++) {
    for (let x = 0; x < a.width; x++) {
      const i = y * a.width + x;
      const p = rgba(a, i), q = rgba(b, i);
      if (p[0] !== q[0] || p[1] !== q[1] || p[2] !== q[2] || p[3] !== q[3]) {
        n++;
        if (x < x0) x0 = x;
        if (y < y0) y0 = y;
        if (x > x1) x1 = x;
        if (y > y1) y1 = y;
      }
    }
  }
  return {
    width: a.width, height: a.height, total_pixels: a.width * a.height, different_pixels: n,
    bounds: n ? [x0, y0, x1 + 1, y1 + 1] : null,
  };
}
