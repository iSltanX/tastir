// The PNG reader and the pixel comparison (P2.2): no browser, no dependency.
// Run: node --test probe/test/

import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { deflateSync } from 'node:zlib';

import { PngError, decodePng, pixelDiff } from '../src/png.ts';

function chunk(type: string, body: Buffer): Buffer {
  const head = Buffer.alloc(8);
  head.writeUInt32BE(body.length, 0);
  head.write(type, 4, 'latin1');
  return Buffer.concat([head, body, Buffer.alloc(4)]); // the reader does not check CRCs
}

/** Encode raw RGB(A) rows with one filter per row (filters 0–4), the way an encoder may. */
function encode(width: number, height: number, channels: 3 | 4, pixels: number[], filters: number[]): Buffer {
  const stride = width * channels;
  const raw = Buffer.alloc(height * (stride + 1));
  const px = (x: number, y: number) => (x < 0 || y < 0 ? 0 : pixels[y * stride + x]);
  for (let y = 0; y < height; y++) {
    const f = filters[y % filters.length];
    raw[y * (stride + 1)] = f;
    for (let x = 0; x < stride; x++) {
      const v = px(x, y), a = px(x - channels, y), b = px(x, y - 1), c = px(x - channels, y - 1);
      const p = a + b - c;
      const pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c);
      const paeth = pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      const pred = [0, a, b, (a + b) >> 1, paeth][f];
      raw[y * (stride + 1) + 1 + x] = (v - pred) & 0xff;
    }
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = channels === 3 ? 2 : 6;
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0)),
  ]);
}

const W = 7, H = 5;
const pixels = Array.from({ length: W * H * 3 }, (_, i) => (i * 37 + (i >> 3) * 11) & 0xff);

describe('PNG reader', () => {
  it('reverses every filter type exactly', () => {
    for (const filters of [[0], [1], [2], [3], [4], [0, 1, 2, 3, 4]]) {
      const img = decodePng(encode(W, H, 3, pixels, filters));
      assert.equal(img.width, W);
      assert.equal(img.height, H);
      assert.deepEqual(Array.from(img.data), pixels, `filters ${filters}`);
    }
  });

  it('refuses what it does not read, with the reason', () => {
    assert.throws(() => decodePng(Buffer.from('not a png')), PngError);
    const png = encode(W, H, 3, pixels, [0]);
    png[8 + 8 + 8] = 16; // IHDR bit depth
    assert.throws(() => decodePng(png), /bit depth 16/);
  });
});

describe('pixel comparison', () => {
  it('counts every differing pixel, by any amount, and bounds them', () => {
    const a = decodePng(encode(W, H, 3, pixels, [4]));
    const changed = pixels.slice();
    changed[(2 * W + 3) * 3 + 1] ^= 1; // pixel (3, 2), green, by one level
    changed[(4 * W + 6) * 3] ^= 0x80; // pixel (6, 4), red
    const b = decodePng(encode(W, H, 3, changed, [1, 2]));
    assert.deepEqual(pixelDiff(a, a), { width: W, height: H, total_pixels: W * H, different_pixels: 0, bounds: null });
    const d = pixelDiff(a, b);
    assert.equal(d.different_pixels, 2);
    assert.deepEqual(d.bounds, [3, 2, 7, 5]);
  });

  it('compares RGB with opaque RGBA as the same pixels', () => {
    const rgba: number[] = [];
    for (let i = 0; i < W * H; i++) rgba.push(pixels[3 * i], pixels[3 * i + 1], pixels[3 * i + 2], 255);
    const d = pixelDiff(decodePng(encode(W, H, 3, pixels, [0])), decodePng(encode(W, H, 4, rgba, [3])));
    assert.equal(d.different_pixels, 0);
  });

  it('refuses images of different sizes', () => {
    const a = decodePng(encode(W, H, 3, pixels, [0]));
    const b = decodePng(encode(W, H - 1, 3, pixels.slice(0, W * (H - 1) * 3), [0]));
    assert.throws(() => pixelDiff(a, b), /differ in size/);
  });
});
