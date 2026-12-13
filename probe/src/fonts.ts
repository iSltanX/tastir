// Font files: reading the identity of a font from its bytes, and resolving system fonts to files.
//
// The browser tells us which face drew a text (`CSS.getPlatformFontsForNode`: family name, PostScript name,
// "custom" flag). To say *which file* that face is we match the PostScript name against
//   - the web fonts the page really downloaded (network responses, and `data:` URLs of @font-face rules),
//     read from their own `name` table, and
//   - for system fonts, the operating system's font index (macOS: system_profiler, Linux: fc-list).
// Anything that cannot be resolved stays an explicit unknown with its reason; nothing is guessed.

import { createHash } from 'node:crypto';
import { execFile } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { inflateSync, brotliDecompressSync } from 'node:zlib';

export type FontFormat = 'sfnt' | 'collection' | 'woff' | 'woff2' | 'unknown';

export type FontInfo = {
  format: FontFormat;
  postscriptName: string | null;
  family: string | null;
  fullName: string | null;
  unitsPerEm: number | null;
  /** True for a font collection (.ttc/.otc): the file holds several faces, the PostScript name selects one. */
  collection: boolean;
  /** Index of the face inside a collection (the one whose PostScript name was asked for, else the first). */
  faceIndex: number | null;
  /** OS/2 usWeightClass. */
  weightClass: number | null;
  /** OS/2 fsSelection italic bit. */
  italic: boolean | null;
  /** PostScript names of the named instances of a variable font (`fvar` postScriptNameID): the browser
   *  reports a variable face drawn at a named instance by that name (`NotoSansArabic-Bold`), not by the
   *  file's default name. Empty for a static font or one whose instances carry no PostScript name. */
  instancePostscriptNames: string[];
  /** The font has an `fvar` table. */
  variable: boolean;
  /** The axes of a variable font: tag to [least, greatest]. */
  axes: Record<string, [number, number]>;
};

export function sha256Hex(buf: Uint8Array): string {
  return createHash('sha256').update(buf).digest('hex');
}

const WOFF2_KNOWN_TAGS = [
  'cmap', 'head', 'hhea', 'hmtx', 'maxp', 'name', 'OS/2', 'post', 'cvt ', 'fpgm', 'glyf', 'loca', 'prep', 'CFF ', 'VORG',
  'EBDT', 'EBLC', 'gasp', 'hdmx', 'kern', 'LTSH', 'PCLT', 'VDMX', 'vhea', 'vmtx', 'BASE', 'GDEF', 'GPOS', 'GSUB', 'EBSC',
  'JSTF', 'MATH', 'CBDT', 'CBLC', 'COLR', 'CPAL', 'SVG ', 'sbix', 'acnt', 'avar', 'bdat', 'bloc', 'bsln', 'cvar', 'fdsc',
  'feat', 'fmtx', 'fvar', 'gvar', 'hsty', 'just', 'lcar', 'mort', 'morx', 'opbd', 'prop', 'trak', 'Zapf', 'Silf', 'Glat',
  'Gloc', 'Feat', 'Sill',
];

type TableReader = { format: FontFormat; collection: boolean; get(tag: string): Buffer | null };

function sfntReader(buf: Buffer, base: number, format: FontFormat, collection: boolean): TableReader {
  const n = buf.readUInt16BE(base + 4);
  const dir = new Map<string, [number, number]>();
  for (let i = 0; i < n; i++) {
    const o = base + 12 + i * 16;
    dir.set(buf.toString('latin1', o, o + 4), [buf.readUInt32BE(o + 8), buf.readUInt32BE(o + 12)]);
  }
  return {
    format, collection,
    get(tag) {
      const e = dir.get(tag);
      return e ? buf.subarray(e[0], e[0] + e[1]) : null;
    },
  };
}

function readBase128(buf: Buffer, pos: number): [number, number] {
  let v = 0;
  for (let i = 0; i < 5; i++) {
    const b = buf[pos + i];
    v = v * 128 + (b & 0x7f);
    if ((b & 0x80) === 0) return [v, pos + i + 1];
  }
  throw new Error('WOFF2: bad UIntBase128');
}

function readerFor(buf: Buffer, want?: string): (TableReader & { faceIndex: number | null }) | null {
  if (buf.length < 12) return null;
  const sig = buf.toString('latin1', 0, 4);
  if (sig === 'wOFF') {
    const n = buf.readUInt16BE(12);
    const dir = new Map<string, Buffer>();
    for (let i = 0; i < n; i++) {
      const o = 44 + i * 20;
      const off = buf.readUInt32BE(o + 4), comp = buf.readUInt32BE(o + 8), orig = buf.readUInt32BE(o + 12);
      const raw = buf.subarray(off, off + comp);
      dir.set(buf.toString('latin1', o, o + 4), comp < orig ? inflateSync(raw) : raw);
    }
    return { format: 'woff', collection: false, faceIndex: null, get: (t) => dir.get(t) ?? null };
  }
  if (sig === 'wOF2') {
    const n = buf.readUInt16BE(12);
    const totalCompressed = buf.readUInt32BE(20);
    let pos = 48;
    const entries: { tag: string; length: number }[] = [];
    for (let i = 0; i < n; i++) {
      const flags = buf[pos++];
      const idx = flags & 0x3f, xform = flags >> 6;
      let tag: string;
      if (idx === 63) { tag = buf.toString('latin1', pos, pos + 4); pos += 4; } else tag = WOFF2_KNOWN_TAGS[idx];
      let origLen: number;
      [origLen, pos] = readBase128(buf, pos);
      let length = origLen;
      const transformed = tag === 'glyf' || tag === 'loca' ? xform === 0 : xform !== 0;
      if (transformed) [length, pos] = readBase128(buf, pos);
      entries.push({ tag, length });
    }
    const data = brotliDecompressSync(buf.subarray(pos, pos + totalCompressed));
    const dir = new Map<string, Buffer>();
    let off = 0;
    for (const e of entries) { dir.set(e.tag, data.subarray(off, off + e.length)); off += e.length; }
    return { format: 'woff2', collection: false, faceIndex: null, get: (t) => dir.get(t) ?? null };
  }
  if (sig === 'ttcf') {
    const n = buf.readUInt32BE(8);
    let fallback: (TableReader & { faceIndex: number | null }) | null = null;
    for (let i = 0; i < n; i++) {
      const r = { ...sfntReader(buf, buf.readUInt32BE(12 + 4 * i), 'collection', true), faceIndex: i };
      fallback ??= r;
      if (!want) return r;
      const name = r.get('name');
      if (name && nameString(name, 6) === want) return r;
    }
    return fallback;
  }
  if (['\x00\x01\x00\x00', 'OTTO', 'true', 'typ1'].includes(sig)) return { ...sfntReader(buf, 0, 'sfnt', false), faceIndex: null };
  return null;
}

function nameString(table: Buffer, id: number): string | null {
  const count = table.readUInt16BE(2), strOff = table.readUInt16BE(4);
  let best: { score: number; value: string } | null = null;
  for (let i = 0; i < count; i++) {
    const o = 6 + i * 12;
    const platform = table.readUInt16BE(o), lang = table.readUInt16BE(o + 4), nameId = table.readUInt16BE(o + 6);
    if (nameId !== id) continue;
    const len = table.readUInt16BE(o + 8), off = table.readUInt16BE(o + 10);
    const raw = table.subarray(strOff + off, strOff + off + len);
    let value: string;
    let score: number;
    if (platform === 3 || platform === 0) {
      value = Buffer.from(raw).swap16().toString('utf16le');
      score = platform === 3 && lang === 0x409 ? 3 : 2;
    } else if (platform === 1) { value = raw.toString('latin1'); score = 1; } else continue;
    if (!best || score > best.score) best = { score, value };
  }
  return best ? best.value : null;
}

/** The PostScript names of the named instances in an `fvar` table (OpenType fvar: header 16 bytes,
 *  axes from axesArrayOffset, then instanceCount records of instanceSize bytes: subfamilyNameID, flags,
 *  axisCount 16.16 coordinates, and postScriptNameID when instanceSize is axisCount*4 + 6). */
function instanceNames(fvar: Buffer, name: Buffer | null): string[] {
  if (!name || fvar.length < 16) return [];
  const axesOffset = fvar.readUInt16BE(4), axisCount = fvar.readUInt16BE(8), axisSize = fvar.readUInt16BE(10);
  const instanceCount = fvar.readUInt16BE(12), instanceSize = fvar.readUInt16BE(14);
  if (instanceSize < axisCount * 4 + 6) return [];
  const out: string[] = [];
  let o = axesOffset + axisCount * axisSize;
  for (let i = 0; i < instanceCount && o + instanceSize <= fvar.length; i++, o += instanceSize) {
    const id = fvar.readUInt16BE(o + 4 + axisCount * 4);
    if (id === 0xffff) continue;
    const ps = nameString(name, id);
    if (ps) out.push(ps);
  }
  return out;
}

export function parseFontBytes(buf: Buffer, wantPostScript?: string): FontInfo {
  const unknown: FontInfo = { format: 'unknown', postscriptName: null, family: null, fullName: null, unitsPerEm: null, collection: false, faceIndex: null, weightClass: null, italic: null, variable: false, instancePostscriptNames: [], axes: {} };
  let reader: (TableReader & { faceIndex: number | null }) | null;
  try { reader = readerFor(buf, wantPostScript); } catch { return unknown; }
  if (!reader) return unknown;
  const name = reader.get('name');
  const head = reader.get('head');
  const os2 = reader.get('OS/2');
  return {
    faceIndex: reader.faceIndex,
    weightClass: os2 && os2.length >= 6 ? os2.readUInt16BE(4) : null,
    italic: os2 && os2.length >= 64 ? (os2.readUInt16BE(62) & 1) === 1 : null,
    variable: reader.get('fvar') !== null,
    axes: (() => { const f = reader.get('fvar'); try { return f ? axisRanges(f) : {}; } catch { return {}; } })(),
    instancePostscriptNames: (() => { const f = reader.get('fvar'); try { return f ? instanceNames(f, name) : []; } catch { return []; } })(),
    format: reader.format,
    collection: reader.collection,
    postscriptName: name ? nameString(name, 6) : null,
    family: name ? (nameString(name, 16) ?? nameString(name, 1)) : null,
    fullName: name ? nameString(name, 4) : null,
    unitsPerEm: head && head.length >= 20 ? head.readUInt16BE(18) : null,
  };
}

export function sniffSfntExtension(buf: Buffer): string {
  const sig = buf.toString('latin1', 0, 4);
  if (sig === 'wOFF') return 'woff';
  if (sig === 'wOF2') return 'woff2';
  if (sig === 'ttcf') return 'ttc';
  if (sig === 'OTTO') return 'otf';
  return 'ttf';
}

export type WebFont = {
  url: string;
  origin: 'network' | 'data-url';
  bytes: Buffer;
  sha256: string;
  info: FontInfo;
};

export function webFontFromBytes(url: string, origin: WebFont['origin'], bytes: Buffer): WebFont {
  return { url, origin, bytes, sha256: sha256Hex(bytes), info: parseFontBytes(bytes) };
}

/** The `data:` font URLs inside an @font-face `src` descriptor. */
/** The axes of an `fvar` table: tag to [least, greatest]. */
function axisRanges(fvar: Buffer): Record<string, [number, number]> {
  const at = fvar.readUInt16BE(4), count = fvar.readUInt16BE(8), size = fvar.readUInt16BE(10);
  const out: Record<string, [number, number]> = {};
  for (let i = 0; i < count; i++) {
    const o = at + i * size;
    out[fvar.toString('latin1', o, o + 4)] = [fvar.readInt32BE(o + 4) / 65536, fvar.readInt32BE(o + 12) / 65536];
  }
  return out;
}

/** The families of a computed `font-family`, in order, unquoted. */
export function familyList(v: string): string[] {
  return Array.from(v.matchAll(/\s*(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)'|([^,"']+))/g))
    .map((m) => (m[1] ?? m[2] ?? m[3] ?? '').replace(/\\(.)/g, '$1').trim())
    .filter((f) => f !== '');
}

/** A `font-weight` descriptor as the weights it declares, `null` for `auto` (the file's own). */
export function weightRange(v: string): [number, number] | null {
  const w = v.trim().split(/\s+/).map((t) => (t === 'normal' ? 400 : t === 'bold' ? 700 : Number(t)));
  if (w.length === 0 || w.length > 2 || w.some((n) => !Number.isFinite(n))) return null;
  return [w[0], w[w.length - 1]];
}

/** What an element asks of a face: its computed weight, style and `font-synthesis-*`. */
export type FaceRequest = { weight: number | null; style: string; synthesisWeight: string; synthesisStyle: string };

/** Chromium synthesises a bold for a weight of at least this from a face of less. */
const BOLD = 600;
/** And an oblique for a slant of at least this many degrees from an upright face (14 is what `italic` asks). */
const SLANT = 14;

/**
 * Whether the browser draws a faux bold or a faux italic: the weight or the slant asked for is one the face does
 * not have, and `font-synthesis` allows it. For a web font the face has what its `@font-face` rule declares, and the
 * file's own when the rule leaves the descriptor out (`auto`); a file that is itself bold is not emboldened again.
 * `null` is what cannot be told. Checked against Chromium 159's raster on static and variable files, with and
 * without descriptors (probe/test/unit.test.ts holds the cases).
 */
export function synthesis(info: FontInfo, request: FaceRequest, rule: { weight: string; style: string } | null, web: boolean): { bold: boolean | null; italic: boolean | null } {
  const bold = (): boolean | null => {
    if (request.synthesisWeight === 'none') return false;
    if (request.weight === null) return null;
    if (request.weight < BOLD) return false;
    const declared = web && rule ? weightRange(rule.weight) : null;
    if (info.variable) {
      if (declared) return declared[1] < BOLD;
      if (!web) return null;
      return info.axes.wght ? info.axes.wght[1] < BOLD : info.weightClass === null ? null : info.weightClass < BOLD;
    }
    if (info.weightClass === null) return declared ? declared[1] < BOLD : null;
    return info.weightClass < BOLD && (declared === null || declared[1] < BOLD);
  };
  const italic = (): boolean | null => {
    if (request.synthesisStyle === 'none') return false;
    const asked = /^oblique\s+(-?[\d.]+)deg/.exec(request.style);
    if (request.style === 'normal' || (asked && Math.abs(Number(asked[1])) < SLANT)) return false;
    if (info.italic === true) return false;
    if (web && rule && !/^(auto|normal)$/.test(rule.style.trim())) return false;
    if (info.variable && (!web || info.axes.slnt || info.axes.ital)) return null;
    return info.italic === null ? null : true;
  };
  return { bold: bold(), italic: italic() };
}

export function dataUrlFonts(src: string): { url: string; bytes: Buffer }[] {
  const out: { url: string; bytes: Buffer }[] = [];
  for (const m of src.matchAll(/url\(\s*(["']?)(data:[^"')]+)\1\s*\)/g)) {
    const u = m[2];
    const comma = u.indexOf(',');
    if (comma < 0) continue;
    const meta = u.slice(5, comma), payload = u.slice(comma + 1);
    out.push({ url: u.length > 120 ? u.slice(0, 80) + '…' + sha256Hex(Buffer.from(u)).slice(0, 12) : u, bytes: /;base64/i.test(meta) ? Buffer.from(payload, 'base64') : Buffer.from(decodeURIComponent(payload), 'latin1') });
  }
  return out;
}

export type SystemFontIndex =
  | { ok: true; byPostScript: Map<string, string[]>; source: string }
  | { ok: false; reason: string };

function run(cmd: string, args: string[], timeoutMs: number): Promise<string> {
  return new Promise((resolve, reject) => {
    execFile(cmd, args, { maxBuffer: 256 * 1024 * 1024, timeout: timeoutMs }, (err, stdout) => (err ? reject(err) : resolve(stdout)));
  });
}

/** Index of the installed fonts by PostScript name. macOS and Linux only; elsewhere an explicit failure. */
export async function loadSystemFontIndex(platform: string = process.platform): Promise<SystemFontIndex> {
  try {
    const byPostScript = new Map<string, string[]>();
    const add = (name: string, path: string) => { const l = byPostScript.get(name) ?? []; if (!l.includes(path)) l.push(path); byPostScript.set(name, l); };
    if (platform === 'darwin') {
      const json = JSON.parse(await run('system_profiler', ['SPFontsDataType', '-json'], 120_000));
      for (const f of json.SPFontsDataType ?? []) {
        if (f.enabled === 'no' || f.valid === 'no') continue;
        for (const t of f.typefaces ?? []) if (t._name) add(t._name, f.path);
      }
      return { ok: true, byPostScript, source: 'system_profiler SPFontsDataType' };
    }
    if (platform === 'linux') {
      const out = await run('fc-list', ['-f', '%{postscriptname}\t%{file}\n'], 60_000);
      for (const line of out.split('\n')) {
        const [ps, file] = line.split('\t');
        if (ps && file) add(ps, file);
      }
      return { ok: true, byPostScript, source: 'fc-list' };
    }
    return { ok: false, reason: `system font resolution is not implemented for the platform ${platform}` };
  } catch (e) {
    return { ok: false, reason: `the system font index could not be read: ${(e as Error).message}` };
  }
}

export async function readFontFile(path: string, wantPostScript: string): Promise<{ sha256: string; length: number; info: FontInfo } | null> {
  try {
    const b = await readFile(path);
    return { sha256: sha256Hex(b), length: b.length, info: parseFontBytes(b, wantPostScript) };
  } catch {
    return null;
  }
}
