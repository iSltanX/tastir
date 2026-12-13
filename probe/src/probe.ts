// The probe: a page in, a probe fragment out. See probe/README.md for the format.

import type { Browser, BrowserContext, CDPSession, Page } from 'playwright-core';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { mkdir, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

import { collectDom, collectFontFaceRules, measureBaselines, unwrapClusters, wrapClusters } from './page-scripts.ts';
import type { BaselineRequest, FontFaceRule, PageElement, PageSnapshot, WrapRequest } from './page-scripts.ts';
import {
  IDENTITY, apply, intersect, invert, isAxisAligned, mapRect, mulLinear, multiply, quadFrame, rect, rectFromArray, round6, sameLinear, union,
} from './geometry.ts';
import type { Linear, Matrix, Rect } from './geometry.ts';
import { assignLines, clusterRect, exactBands, lineBands, offsetMap, utf16ToCodepoint } from './text.ts';
import { paintOrder } from './paint-order.ts';
import { launchChromium } from './browser.ts';
import { sandboxOffWarning } from './sandbox.ts';
import { dataUrlFonts, familyList, loadSystemFontIndex, readFontFile, sniffSfntExtension, synthesis, webFontFromBytes, weightRange } from './fonts.ts';
import type { FontInfo } from './fonts.ts';
import type { SystemFontIndex, WebFont } from './fonts.ts';

export const FRAGMENT_FORMAT = 'tastir.probe-fragment/0.1';
const XHTML = 'http://www.w3.org/1999/xhtml';
/** Beyond every coordinate the engine lays out (its layout unit is 1/64 px in 32 bits). */
const FARTHEST = 2 ** 25;
const PKG = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8')) as { name: string; version: string; dependencies: Record<string, string> };

export type ProbeOptions = {
  /** A path to an HTML file, or a URL. */
  source: string;
  viewport?: { width: number; height: number };
  deviceScaleFactor?: number;
  /** Directory where the bytes of web fonts are written, named `<sha256>.<ext>`. Omit to keep them out of the output. */
  fontsDir?: string;
  /** Resolve system fonts to files (macOS: system_profiler takes about ten seconds). Default true. */
  systemFonts?: boolean;
  /**
   * Path of the Chromium headless shell. Default: the one playwright-core 1.65.2 expects (build 1255).
   * Chromium runs with its sandbox unless the environment has TASTIR_PROBE_NO_SANDBOX=1 (src/sandbox.ts).
   */
  executablePath?: string;
  /** TESTING ONLY. Use the faulty marker of E4 and D2 (a `<span>` appended to the element), to show the suite rejects it. */
  naiveMarker?: boolean;
  /** Extra time to wait after load, for pages that settle late. */
  settleMs?: number;
  /**
   * Write a PNG of the viewport here, at the page's device pixel ratio, taken after load (fonts
   * ready, settle time spent) and before the probe touches the document (no marker, no wrapper):
   * the raster of the page as measured. The fragment does not change.
   */
  screenshotPath?: string;
};

type Unknown = { unknown: string; detail?: string };
const unknown = (reason: string, detail?: string): Unknown => (detail === undefined ? { unknown: reason } : { unknown: reason, detail });

type Frame = { id: string; parent: string | null; unit: 'css-px'; y_axis: 'down'; direction?: string; transform: Matrix; cum: Matrix };

function sourceUri(source: string): string {
  return /^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//.test(source) || source.startsWith('file:') ? source : pathToFileURL(resolve(source)).href;
}

function parseVariations(v: string): Record<string, number> {
  const out: Record<string, number> = {};
  for (const m of v.matchAll(/["']([A-Za-z0-9 ]{4})["']\s+(-?[\d.]+)/g)) out[m[1]] = Number(m[2]);
  return out;
}

function parseWeight(v: string): number | null {
  const n = Number(v);
  return Number.isFinite(n) ? n : v === 'bold' ? 700 : v === 'normal' ? 400 : null;
}

/** Faux bold / faux italic: what the browser synthesises when the face does not have the weight or slant asked for. */
function addSynthesis(rec: Record<string, unknown>, info: FontInfo, synth: ReturnType<typeof synthesis>): void {
  rec.file_weight_class = info.weightClass ?? unknown('not-computed', 'no OS/2 table');
  rec.variable = info.variable;
  rec.synthesis = {
    bold: synth.bold ?? unknown('not-computed', 'the weight of the file, or the one asked for, is unknown, or the system chose the instance of a variable font'),
    italic: synth.italic ?? unknown('not-computed', 'whether the file is upright is unknown, or its slant is an axis'),
  };
}

const isInlineBox = (e: PageElement) => e.display === 'inline' && e.namespace === XHTML && !e.opaque;
const isDiagonal = (m: Matrix) => Math.abs(m[1]) < 1e-9 && Math.abs(m[2]) < 1e-9;

export async function probe(opts: ProbeOptions): Promise<{ fragment: Record<string, unknown>; fontFiles: Map<string, Buffer> }> {
  const t0 = Date.now();
  const warnings: string[] = [];
  const uri = sourceUri(opts.source);
  const viewport = opts.viewport ?? { width: 1280, height: 800 };
  const dpr = opts.deviceScaleFactor ?? 1;

  // Chromium's sandbox is on unless TASTIR_PROBE_NO_SANDBOX=1, which is then said in the fragment too.
  const { browser, sandbox }: { browser: Browser; sandbox: boolean } = await launchChromium(opts.executablePath);
  if (!sandbox) warnings.push(sandboxOffWarning());
  try {
    const context: BrowserContext = await browser.newContext({ viewport, deviceScaleFactor: dpr });
    const page: Page = await context.newPage();

    // --- network: web font bytes straight from the responses ---
    const webFonts: WebFont[] = [];
    const pendingBodies: Promise<void>[] = [];
    const failedFonts: { url: string; reason: string }[] = [];
    page.on('response', (r) => {
      if (r.request().resourceType() !== 'font') return;
      pendingBodies.push(
        r.body().then((b) => { webFonts.push(webFontFromBytes(r.url(), 'network', b)); })
          .catch((e) => { failedFonts.push({ url: r.url(), reason: String(e.message ?? e) }); }),
      );
    });

    const response = await page.goto(uri, { waitUntil: 'load' });
    await page.evaluate(() => document.fonts.ready);
    if (opts.settleMs) await page.waitForTimeout(opts.settleMs);
    await Promise.all(pendingBodies);
    // The scene is the page at its origin, whatever its address or its scripts scrolled to: so is the picture.
    // A smooth scroll under way goes on over an instant one: hold the origin until the page stays there.
    await page.evaluate(async () => {
      for (let frame = 0, still = 0; frame < 240 && still < 3; frame++) {
        window.scrollTo({ left: 0, top: 0, behavior: 'instant' });
        await new Promise((r) => requestAnimationFrame(r));
        still = window.scrollX === 0 && window.scrollY === 0 ? still + 1 : 0;
      }
    });
    if (opts.screenshotPath) {
      await mkdir(dirname(resolve(opts.screenshotPath)), { recursive: true });
      // The viewport only, one pixel per device pixel (Playwright's defaults otherwise, as the
      // research renders that the repair is checked against).
      await page.screenshot({ path: opts.screenshotPath, type: 'png', scale: 'device' });
    }

    let docSha: string | Unknown;
    try {
      docSha = response ? createHash('sha256').update(await response.body()).digest('hex') : unknown('not-computed', 'no navigation response');
    } catch (e) {
      docSha = unknown('not-computed', 'the document body could not be read: ' + (e as Error).message);
    }

    const ruleInfo = await page.evaluate(collectFontFaceRules);
    if (ruleInfo.inaccessibleSheets > 0) warnings.push(`${ruleInfo.inaccessibleSheets} style sheet(s) could not be read (cross-origin): their @font-face descriptors are unknown`);
    for (const rule of ruleInfo.rules) {
      for (const d of dataUrlFonts(rule.src)) {
        const f = webFontFromBytes(d.url, 'data-url', d.bytes);
        if (!webFonts.some((w) => w.sha256 === f.sha256 && w.origin === 'data-url')) webFonts.push(f);
      }
    }

    const snap: PageSnapshot = await page.evaluate(collectDom);
    const els = snap.elements;
    if (snap.scroll.x !== 0 || snap.scroll.y !== 0) throw new Error(`the page is scrolled to ${snap.scroll.x}, ${snap.scroll.y} and does not go back to its origin: its boxes cannot be read in page coordinates`);

    const aux = await page.evaluate(() => ({
      animations: document.getAnimations().length,
      fontFaces: Array.from(document.fonts).map((f) => [f.family, f.status] as [string, string]),
      readyState: document.readyState,
      allTags: Array.from(document.querySelectorAll('*')).map((e) => e.localName),
    }));
    if (aux.animations > 0) warnings.push(`${aux.animations} animation(s) are running: geometry was read at one instant`);
    for (const [fam, st] of aux.fontFaces) if (st === 'error') warnings.push(`font face "${fam}" has status "${st}"`);

    // --- CDP: box models (transforms) and the faces that drew each text ---
    const cdp: CDPSession = await context.newCDPSession(page);
    await cdp.send('DOM.enable', { includeWhitespace: 'all' } as never).catch(() => cdp.send('DOM.enable'));
    await cdp.send('CSS.enable');
    const flat = (await cdp.send('DOM.getFlattenedDocument', { depth: -1 })) as { nodes: CdpNode[] };
    // The flattened document is not in document order: rebuild the tree from parent ids and walk it.
    const childrenOf = new Map<number, CdpNode[]>();
    let docNode: CdpNode | undefined;
    for (const n of flat.nodes) {
      if (n.parentId === undefined) { if (n.nodeType === 9) docNode = n; continue; }
      if (!childrenOf.has(n.parentId)) childrenOf.set(n.parentId, []);
      childrenOf.get(n.parentId)!.push(n);
    }
    const cdpEls: CdpNode[] = [];
    const walkCdp = (n: CdpNode) => {
      if (n.nodeType === 1) cdpEls.push(n);
      for (const c of childrenOf.get(n.nodeId) ?? []) walkCdp(c);
    };
    if (docNode) walkCdp(docNode);
    if (cdpEls.length !== aux.allTags.length || cdpEls.some((n, i) => n.localName.toLowerCase() !== aux.allTags[i].toLowerCase())) {
      throw new Error('the CDP element list does not line up with document.querySelectorAll("*"): cannot map box models to elements');
    }

    const quads: (number[] | null)[] = await Promise.all(
      els.map(async (e) => {
        if (isInlineBox(e)) return null;
        try {
          const m = (await cdp.send('DOM.getBoxModel', { nodeId: cdpEls[e.domIndex].nodeId })) as { model: { border: number[] } };
          return m.model.border;
        } catch {
          return null;
        }
      }),
    );

    type PlatformFont = { familyName: string; postScriptName: string; isCustomFont: boolean; glyphCount: number };
    const nodeFonts = new Map<string, PlatformFont[] | null>(); // key: `${element}:${childIndex}`
    await Promise.all(
      els.flatMap((e) => {
        const kids = childrenOf.get(cdpEls[e.domIndex].nodeId) ?? [];
        const cdpTexts = kids.filter((k) => k.nodeType === 3);
        let ptr = 0;
        return e.texts.map(async (t) => {
          // The page lists text nodes in child order; CDP lists the same text nodes (maybe fewer whitespace-only ones), so match by content in order.
          while (ptr < cdpTexts.length && cdpTexts[ptr].nodeValue !== t.data) ptr++;
          const key = `${e.index}:${t.childIndex}`;
          if (ptr >= cdpTexts.length) { nodeFonts.set(key, null); return; }
          const node = cdpTexts[ptr++];
          try {
            const r = (await cdp.send('CSS.getPlatformFontsForNode', { nodeId: node.nodeId })) as { fonts: PlatformFont[] };
            nodeFonts.set(key, r.fonts);
          } catch {
            nodeFonts.set(key, null);
          }
        });
      }),
    );

    // --- text drawn with several faces: ask for the face of each cluster, with the node temporarily split ---
    const clusterFonts = new Map<string, (PlatformFont[] | null)[]>(); // key -> per cluster
    {
      const wraps: WrapRequest[] = [];
      let nextId = 0;
      for (const e of els) {
        for (const t of e.texts) {
          const key = `${e.index}:${t.childIndex}`;
          if ((nodeFonts.get(key)?.length ?? 0) > 1) {
            wraps.push({ domIndex: e.domIndex, childIndex: t.childIndex, clusters: t.clusters.map((c) => [c.s, c.e] as [number, number]), firstId: nextId });
            nextId += t.clusters.length;
          }
        }
      }
      if (wraps.length > 0) {
        await page.evaluate(wrapClusters, wraps);
        try {
          const flat2 = (await cdp.send('DOM.getFlattenedDocument', { depth: -1 })) as { nodes: CdpNode[] & { attributes?: string[] }[] };
          const kids2 = new Map<number, CdpNode[]>();
          for (const n of flat2.nodes as (CdpNode & { attributes?: string[] })[]) if (n.parentId !== undefined) { if (!kids2.has(n.parentId)) kids2.set(n.parentId, []); kids2.get(n.parentId)!.push(n); }
          const perId = new Map<number, PlatformFont[] | null>();
          await Promise.all((flat2.nodes as (CdpNode & { attributes?: string[] })[]).filter((n) => n.nodeType === 1 && n.localName === 'tastir-seg').map(async (n) => {
            const at = n.attributes ?? [];
            const id = Number(at[at.indexOf('data-tastir-seg') + 1]);
            const child = (kids2.get(n.nodeId) ?? []).find((k) => k.nodeType === 3);
            if (!child) { perId.set(id, null); return; }
            try { perId.set(id, ((await cdp.send('CSS.getPlatformFontsForNode', { nodeId: child.nodeId })) as { fonts: PlatformFont[] }).fonts); } catch { perId.set(id, null); }
          }));
          let id = 0;
          for (const w of wraps) {
            const e = els.find((x) => x.domIndex === w.domIndex)!;
            clusterFonts.set(`${e.index}:${w.childIndex}`, w.clusters.map(() => perId.get(id++) ?? null));
          }
        } finally {
          const un = await page.evaluate(unwrapClusters);
          if (!un.restored) warnings.push('the page differs after the face-attribution wrappers were removed');
        }
      }
    }

    // --- frames: one per element that introduces a linear transform ---
    const ids = els.map((e) => (e.anchor.unique ? e.anchor.selector : `${e.anchor.selector}@${e.index}`));
    const frames: Frame[] = [{ id: 'page', parent: null, unit: 'css-px', y_axis: 'down', direction: snap.rootDirection, transform: IDENTITY, cum: IDENTITY }];
    const frameOf: number[] = []; // index into frames
    const quadRect: (Rect | null)[] = [];
    const layout: (Rect | null)[] = [];
    const geomNote: (string | null)[] = [];
    const cumLinear: Linear[] = []; // linear part of the cumulative CSS transform, exact
    const non3d: boolean[] = []; // a 3D transform somewhere up the chain
    const unframed: boolean[] = []; // no affine frame maps the element, or one that holds it, to the page
    for (const e of els) {
      const parentFrame = e.parent < 0 ? 0 : frameOf[e.parent];
      const pf = frames[parentFrame];
      const parentLin: Linear = e.parent < 0 ? [1, 0, 0, 1] : cumLinear[e.parent];
      const lin: Linear = isInlineBox(e) || !e.ownLinear ? parentLin : mulLinear(parentLin, e.ownLinear);
      cumLinear.push(lin);
      non3d.push((e.parent >= 0 && non3d[e.parent]) || e.own3d);
      unframed.push((e.parent >= 0 && unframed[e.parent]) || non3d[e.index]);
      let fi = parentFrame;
      let note: string | null = null;
      let lay: Rect | null = null;
      let qr: Rect | null = null;
      if (e.display === 'contents') {
        note = 'display: contents: the element has no box';
      } else if (isInlineBox(e)) {
        const inv = invert(pf.cum);
        if (inv && isAxisAligned(pf.cum)) lay = mapRect(inv, rectFromArray(e.rect));
        else note = 'an inline box inside a rotated or skewed frame: its client rect is an axis-aligned bound in page space and cannot be mapped back exactly';
        qr = rectFromArray(e.rect);
      } else {
        const q = quads[e.index];
        qr = q
          ? rect(Math.min(q[0], q[2], q[4], q[6]), Math.min(q[1], q[3], q[5], q[7]), Math.max(q[0], q[2], q[4], q[6]), Math.max(q[1], q[3], q[5], q[7]))
          : rectFromArray(e.rect);
        const fit = q && !non3d[e.index] ? quadFrame(q, lin) : null;
        if (fit) {
          if (!sameLinear(fit.m, pf.cum, 1e-9)) {
            const rel = multiply(invert(pf.cum)!, fit.m);
            frames.push({ id: `frame:${ids[e.index]}`, parent: pf.id, unit: 'css-px', y_axis: 'down', transform: rel.map(round6) as Matrix, cum: fit.m });
            fi = frames.length - 1;
            lay = rect(0, 0, fit.w, fit.h);
          } else {
            // Same linear part as the frame it lives in: only a translation apart. Its corner and the size the quad gave,
            // not its bounds in the page, which are wider than it where the frame is turned.
            const at = apply(invert(pf.cum)!, { x: fit.m[4], y: fit.m[5] });
            lay = rect(at.x, at.y, at.x + fit.w, at.y + fit.h);
          }
        } else if (non3d[e.index]) {
          note = 'the element is under a 3D transform: its box is not described by an affine frame';
        } else if (q) {
          note = 'the border box is not the image of a rectangle under the CSS transform (perspective projection, a motion path, or a degenerate scale)';
          unframed[e.index] = true;
        } else {
          note = 'no box model: the browser reported no box for this element';
          if (isAxisAligned(pf.cum) && invert(pf.cum)) lay = mapRect(invert(pf.cum)!, rectFromArray(e.rect));
        }
      }
      frameOf.push(fi);
      quadRect.push(qr);
      layout.push(lay);
      geomNote.push(note);
    }

    // --- stacking and painting ---
    const order = paintOrder(els.map((e) => ({
      index: e.index, parent: e.parent, display: e.display, position: e.stack.position, zIndex: e.stack.zIndex, float: e.stack.float,
      parentDisplay: e.stack.parentDisplay, creates: e.stack.creates, hasText: e.texts.length > 0,
    })));
    const effOpacity: number[] = [];
    for (const e of els) effOpacity.push(round6(e.opacity * (e.parent >= 0 ? effOpacity[e.parent] : 1)));

    // --- clipping: padding boxes of the ancestors that clip, along the containing-block chain ---
    const padPage = (i: number): Rect | null => {
      const e = els[i];
      const lay = layout[i];
      const f = frames[frameOf[i]];
      if (!lay) return null;
      // Computed lengths and `client*` are without the zoom in force; the box is with it.
      const z = e.zoom;
      const px = (p: string) => (parseFloat(e.computed[p]) || 0) * z;
      const bl = px('border-left-width'), br = px('border-right-width');
      const bt = px('border-top-width'), bb = px('border-bottom-width');
      const pad = { l: e.padBox.l * z, t: e.padBox.t * z, w: e.padBox.w * z, h: e.padBox.h * z };
      const expW = lay.x1 - lay.x0 - bl - br, expH = lay.y1 - lay.y0 - bt - bb;
      const useExp = Math.abs(pad.w - expW) < Math.max(1, z) && Math.abs(pad.h - expH) < Math.max(1, z);
      const l = useExp ? bl : pad.l, t = useExp ? bt : pad.t;
      const w = useExp ? expW : pad.w, h = useExp ? expH : pad.h;
      const box = rect(lay.x0 + l, lay.y0 + t, lay.x0 + l + w, lay.y0 + t + h);
      // An axis it does not clip on (`overflow: clip visible`) has no edge there: the farthest the engine lays out.
      return mapRect(f.cum, rect(e.clipsX ? box.x0 : -FARTHEST, e.clipsY ? box.y0 : -FARTHEST, e.clipsX ? box.x1 : FARTHEST, e.clipsY ? box.y1 : FARTHEST));
    };
    const container = (i: number): number => {
      const e = els[i];
      const pos = e.stack.position;
      let a = e.parent;
      if (pos === 'fixed') { while (a >= 0 && !els[a].cbForFixed) a = els[a].parent; return a; }
      if (pos === 'absolute') { while (a >= 0 && !els[a].cbForAbs) a = els[a].parent; return a; }
      return a;
    };
    const bodyIdx = els.findIndex((e) => e.tag === 'body');
    const rootOverflowVisible = els[0] && els[0].computed['overflow-x'] === 'visible' && els[0].computed['overflow-y'] === 'visible';
    const clipOf = (i: number): { clip: Rect | null | Unknown; by: string[] } => {
      const chain: number[] = [];
      for (let a = container(i), guard = 0; a >= 0 && guard < 10_000; a = container(a), guard++) {
        if (!els[a].clipsDescendants) continue;
        if (a === bodyIdx && rootOverflowVisible) continue; // body's overflow propagates to the viewport
        chain.push(a);
      }
      if (chain.length === 0) return { clip: null, by: [] };
      let r: Rect | null = null;
      for (const a of chain) {
        const p = padPage(a);
        if (!p) return { clip: unknown('not-computed', 'a clipping ancestor has no layout box'), by: chain.map((c) => ids[c]) };
        r = r ? intersect(r, p) : p;
      }
      const f = frames[frameOf[i]];
      const inv = invert(f.cum);
      if (!inv || !isAxisAligned(f.cum)) return { clip: unknown('unsupported-by-adapter', 'the clip, an axis-aligned page rectangle, cannot be mapped exactly into a rotated frame'), by: chain.map((c) => ids[c]) };
      return { clip: mapRect(inv, r!), by: chain.map((c) => ids[c]) };
    };

    // --- text: lines, clusters, baseline requests ---
    type NodePlan = {
      el: PageElement; ti: number; offsets: ReturnType<typeof offsetMap>; baseCp: number;
      lines: { first: number; last: number; box: Rect; fragments: Rect[]; page: Rect }[];
      clusterLine: number[]; clusterRect: (Rect | null)[]; ok: boolean; why: string | null;
    };
    const plans: NodePlan[] = [];
    const requests: BaselineRequest[] = [];
    const contentOf = new Map<number, { content: string; bases: number[] }>();
    for (const e of els) {
      if (e.texts.length === 0) continue;
      let cp = 0;
      const bases: number[] = [];
      let content = '';
      for (const t of e.texts) { bases.push(cp); cp += offsetMap(t.data).length; content += t.data; }
      contentOf.set(e.index, { content, bases });
      e.texts.forEach((t, ti) => {
        const offsets = offsetMap(t.data);
        const f = frames[frameOf[e.index]];
        const inv = invert(f.cum);
        const plan: NodePlan = { el: e, ti, offsets, baseCp: bases[ti], lines: [], clusterLine: [], clusterRect: [], ok: true, why: null };
        plans.push(plan);
        if (unframed[e.index]) { plan.ok = false; plan.why = 'the text is under a transform no affine frame describes (3D, perspective or a motion path)'; return; }
        if (!inv || !isDiagonal(f.cum)) { plan.ok = false; plan.why = 'the text is inside a rotated or skewed frame: client rects are axis-aligned bounds in page space'; return; }
        if (e.computed['writing-mode'] !== 'horizontal-tb') { plan.ok = false; plan.why = `writing-mode ${e.computed['writing-mode']} is outside version 0 (horizontal-tb only)`; return; }
        const nodeRects = t.rects.map((r) => mapRect(inv, rectFromArray(r)));
        const bands = lineBands(nodeRects);
        const clusters = t.clusters.map((c) => ({ s: c.s, e: c.e, rect: c.rects.length ? mapRect(inv, clusterRect(c.rects.map(rectFromArray))!) : null }));
        const lineOf = assignLines(clusters, bands);
        plan.clusterLine = lineOf;
        plan.clusterRect = clusters.map((c) => c.rect);
        const lines: NodePlan['lines'] = [];
        bands.forEach((b, bi) => {
          const idx = lineOf.map((l, i) => [l, i] as const).filter(([l]) => l === bi).map(([, i]) => i);
          if (idx.length === 0) return;
          lines.push({ first: idx[0], last: idx[idx.length - 1], box: b.rect, fragments: b.fragments, page: mapRect(f.cum, b.rect) });
        });
        // Re-index cluster lines after dropping empty bands.
        const remap = new Map<number, number>();
        const used = [...new Set(lineOf)].sort((a, b) => a - b);
        used.forEach((u, k) => remap.set(u, k));
        plan.clusterLine = lineOf.map((l) => remap.get(l)!);
        plan.lines = lines;
        const ends = lines.map((ln) => {
          const visible = (k: number) => {
            const cl = clusters[k];
            return !!cl.rect && cl.rect.x1 - cl.rect.x0 > 0 && /\S/.test(t.data.slice(cl.s, cl.e));
          };
          let lastVisible = -1, firstVisible = -1;
          for (let k = ln.last; k >= ln.first; k--) if (visible(k)) { lastVisible = k; break; }
          for (let k = ln.first; k <= ln.last; k++) if (visible(k)) { firstVisible = k; break; }
          if (lastVisible < 0) return null;
          const cands = [clusters[lastVisible].e, clusters[ln.last].e, clusters[firstVisible].s];
          return cands.filter((v, i) => cands.indexOf(v) === i);
        });
        const probes: BaselineRequest['probes'] = [];
        lines.forEach((ln) => {
          const vis: number[] = [];
          for (let k = ln.first; k <= ln.last; k++) {
            const cl = clusters[k];
            if (cl.rect && cl.rect.x1 - cl.rect.x0 > 0 && /\S/.test(t.data.slice(cl.s, cl.e))) vis.push(k);
          }
          for (const k of vis.length > 1 ? [vis[0], vis[vis.length - 1]] : vis) {
            const c = t.clusters[k];
            const u = union(c.rects.map(rectFromArray))!;
            probes.push([c.s, c.e, [u.x0, u.y0, u.x1, u.y1]]);
          }
        });
        requests.push({
          domIndex: e.domIndex, childIndex: t.childIndex, ends,
          bands: lines.map((ln) => [ln.page.y0, ln.page.y1] as [number, number]),
          textBands: exactBands(t.rects.map(rectFromArray)).map((b) => [b[0], b[1]] as [number, number]),
          probes,
        });
      });
    }

    const report = requests.length
      ? await page.evaluate(measureBaselines, { requests, options: { naive: !!opts.naiveMarker } })
      : { results: [], restored: true, restoredDetail: 'no marker needed', markersInserted: 0 };
    if (!report.restored) warnings.push('the page differs after the markers were removed: ' + report.restoredDetail);
    const baselineOf = new Map<string, (typeof report.results)[number]>();
    for (const r of report.results) baselineOf.set(`${els.findIndex((e) => e.domIndex === r.domIndex)}:${r.childIndex}`, r);

    // --- fonts ---
    const needSystem = opts.systemFonts !== false && [...nodeFonts.values()].some((l) => l && l.some((f) => !f.isCustomFont));
    let systemIndex: SystemFontIndex | null = null;
    if (needSystem) systemIndex = await loadSystemFontIndex();
    else if (opts.systemFonts === false) systemIndex = { ok: false, reason: 'system font resolution was switched off (--no-system-fonts)' };
    const fontFiles = new Map<string, Buffer>();
    type FaceRec = Record<string, unknown> & { id: string };
    const faces = new Map<string, FaceRec>();
    // The `@font-face` rule a web font is drawn by: one whose source is the file, of a family the element asks for
    // (the first in its list), and of those the one that declares the weight asked for.
    const ruleFor = (e: PageElement, files: WebFont[], weight: number | null): FontFaceRule | null => {
      const sources = new Set(files.map((w) => w.url));
      const families = familyList(e.computed['font-family']).map((f) => f.toLowerCase());
      const named = ruleInfo.rules
        .filter((r) => r.urls.some((u) => sources.has(u)) || dataUrlFonts(r.src).some((d) => sources.has(d.url)))
        .map((r) => ({ r, at: families.indexOf(r.family.toLowerCase()) }))
        .filter(({ at }) => at >= 0)
        .sort((a, b) => a.at - b.at);
      const same = named.filter(({ at }) => at === named[0].at).map(({ r }) => r);
      const declares = (r: FontFaceRule) => { const w = weightRange(r.weight); return weight !== null && w !== null && w[0] <= weight && weight <= w[1]; };
      return same.find(declares) ?? same[0] ?? null;
    };
    const faceFor = async (pf: PlatformFont, e: PageElement): Promise<string> => {
      const weight = parseWeight(e.computed['font-weight']);
      const style = e.computed['font-style'];
      const variations = parseVariations(e.computed['font-variation-settings']);
      const request = { weight, style, synthesisWeight: e.computed['font-synthesis-weight'], synthesisStyle: e.computed['font-synthesis-style'] };
      // A variable face drawn at a named instance is reported by the instance's PostScript name.
      const matches = !pf.isCustomFont ? [] : webFonts.filter((w) => w.info.postscriptName === pf.postScriptName
        || w.info.instancePostscriptNames.includes(pf.postScriptName));
      const rule = pf.isCustomFont ? ruleFor(e, matches, weight) : null;
      // The same file under two rules is two faces: what they declare decides the weight drawn and what is synthesised.
      const key = JSON.stringify([pf.postScriptName, pf.isCustomFont, weight, style, variations, rule && [rule.weight, rule.style],
        request.synthesisWeight, request.synthesisStyle]);
      const known = faces.get(key);
      if (known) return known.id;
      const id = `font-${faces.size}`;
      const rec: FaceRec = {
        id, requested: e.computed['font-family'], family: pf.familyName, postscript_name: pf.postScriptName, custom: pf.isCustomFont,
        ...(weight !== null ? { weight } : {}), style, variations,
      } as FaceRec;
      if (pf.isCustomFont) {
        const distinct = [...new Set(matches.map((m) => m.sha256))];
        if (distinct.length === 1) {
          const w = matches[0];
          rec.file = { kind: 'web', uri: w.url, origin: w.origin };
          rec.sha256 = w.sha256;
          rec.byte_length = w.bytes.length;
          rec.format = w.info.format;
          rec.units_per_em = w.info.unitsPerEm ?? unknown('not-computed', 'the font has no readable head table');
          fontFiles.set(w.sha256, w.bytes);
          addSynthesis(rec, w.info, synthesis(w.info, request, rule, true));
          if (opts.fontsDir) rec.bytes_path = `${w.sha256}.${sniffSfntExtension(w.bytes)}`;
          rec.font_face = rule ? { family: rule.family, weight: rule.weight, style: rule.style, stretch: rule.stretch, unicode_range: rule.unicodeRange } : unknown('not-computed', 'no @font-face rule with this source was found');
        } else {
          rec.file = { kind: 'unresolved' };
          const why = distinct.length === 0
            ? `no downloaded web font has the PostScript name ${pf.postScriptName}`
            : `${distinct.length} different downloaded web fonts have the PostScript name ${pf.postScriptName}`;
          rec.sha256 = unknown('font-file-unavailable', why);
          rec.units_per_em = unknown('font-file-unavailable', why);
          warnings.push(why);
        }
      } else if (systemIndex && systemIndex.ok) {
        const paths = systemIndex.byPostScript.get(pf.postScriptName) ?? [];
        if (paths.length >= 1) {
          const h = await readFontFile(paths[0], pf.postScriptName);
          rec.file = { kind: 'system', path: paths[0], collection: /\.(ttc|otc)$/i.test(paths[0]), ...(h && h.info.faceIndex !== null ? { face_index: h.info.faceIndex } : {}) };
          if (paths.length > 1) rec.alternate_paths = paths.slice(1);
          if (h) {
            rec.sha256 = h.sha256;
            rec.byte_length = h.length;
            rec.format = h.info.format;
            rec.units_per_em = h.info.unitsPerEm ?? unknown('not-computed', 'the file has no readable head table');
            if (h.info.postscriptName !== pf.postScriptName) warnings.push(`the file ${paths[0]} does not contain a face named ${pf.postScriptName} (it reports ${h.info.postscriptName})`);
            addSynthesis(rec, h.info, synthesis(h.info, request, null, false));
          } else {
            rec.sha256 = unknown('font-file-unavailable', `the file ${paths[0]} could not be read`);
            rec.units_per_em = unknown('font-file-unavailable', 'no file');
          }
        } else {
          rec.file = { kind: 'unresolved' };
          rec.sha256 = unknown('font-file-unavailable', `the system font index (${systemIndex.source}) has no font with the PostScript name ${pf.postScriptName}`);
          rec.units_per_em = unknown('font-file-unavailable', 'no file');
        }
      } else {
        rec.file = { kind: 'unresolved' };
        const why = systemIndex && !systemIndex.ok ? systemIndex.reason : 'system fonts were not resolved';
        rec.sha256 = unknown('font-file-unavailable', why);
        rec.units_per_em = unknown('font-file-unavailable', why);
      }
      faces.set(key, rec);
      return id;
    };

    // --- assemble elements ---
    const elementsOut: Record<string, unknown>[] = [];
    for (const e of els) {
      const i = e.index;
      const f = frames[frameOf[i]];
      const cl = clipOf(i);
      const lay = layout[i];
      const geometry: Record<string, unknown> = {
        layout: lay ? { rect: lay, source: 'adapter' } : unknown('not-computed', geomNote[i] ?? 'no layout box'),
        bounds_page: quadRect[i] ?? unknown('not-computed', 'no box'),
      };
      if (isInlineBox(e) && e.clientRects.length > 1) {
        const inv = invert(frames[frameOf[i]].cum);
        geometry.fragments = inv && isAxisAligned(frames[frameOf[i]].cum) ? e.clientRects.map((r) => mapRect(inv, rectFromArray(r))) : unknown('unsupported-by-adapter', 'rotated frame');
      }
      const bg = e.computed['background-color'];
      const kind = e.texts.length > 0 ? 'text' : e.opaque && !['select', 'textarea', 'input'].includes(e.opaque) ? 'image' : 'box';
      const out: Record<string, unknown> = {
        id: ids[i],
        anchor: { kind: 'css-selector', selector: e.anchor.selector, unique: e.anchor.unique },
        tag: e.tag,
        kind,
        parent: e.parent >= 0 ? ids[e.parent] : null,
        frame: f.id,
        paint_order: order.box[i],
        ...(order.text[i] !== null ? { paint_order_text: order.text[i] } : {}),
        stacking_context: e.stack.creates,
        direction: e.computed['direction'],
        geometry,
        clip: cl.clip,
        clip_by: cl.by,
        paint: {
          color: e.computed['color'],
          background: bg === 'rgba(0, 0, 0, 0)' || bg === 'transparent' ? null : bg,
          opacity: e.opacity,
          effective_opacity: effOpacity[i],
        },
        computed: e.computed,
        ...(e.lang ? { language: e.lang } : {}),
        ...(e.zoom !== 1 ? { zoom: round6(e.zoom) } : {}),
        ...(e.opaque ? { opaque: e.opaque } : {}),
        ...(e.generated.length ? { generated_content: e.generated } : {}),
      };
      if (e.texts.length > 0) {
        const { content, bases } = contentOf.get(i)!;
        const nodes: Record<string, unknown>[] = [];
        for (let ti = 0; ti < e.texts.length; ti++) {
          const t = e.texts[ti];
          const plan = plans.find((p) => p.el === e && p.ti === ti)!;
          const key = `${i}:${t.childIndex}`;
          const base = bases[ti];
          const rng = (s: number, en: number) => ({ start: base + s, end: base + en, unit: 'codepoint' });
          const fl = nodeFonts.get(key);
          let font: unknown;
          let faceList: unknown;
          if (!fl) {
            font = unknown('not-computed', 'the browser did not report the faces of this text node');
            faceList = unknown('not-computed', 'the browser did not report the faces of this text node');
          } else {
            const refs: { font: string; glyph_count: number }[] = [];
            for (const pfn of fl) refs.push({ font: await faceFor(pfn, e), glyph_count: pfn.glyphCount });
            faceList = refs;
            font = refs.length === 1 ? refs[0].font : refs.length === 0 ? unknown('not-computed', 'no glyph was drawn for this text') : unknown('not-computed', `${refs.length} faces drew this text node: see "segments" for the face of each cluster`);
          }
          // Faces by range: one segment for a text drawn with one face, per-cluster attribution otherwise.
          let segments: unknown;
          const wholeNode = rng(0, plan.offsets.length);
          if (!fl) segments = [{ range: wholeNode, font }];
          else if (fl.length <= 1) segments = [{ range: wholeNode, font }];
          else {
            const cf = clusterFonts.get(key);
            if (!cf) segments = unknown('not-computed', 'the face of each cluster could not be asked of the browser');
            else {
              const perCluster: (string | Unknown | null)[] = [];
              for (const list of cf) {
                if (list === null) perCluster.push(unknown('not-computed', 'the browser did not answer for this cluster'));
                else if (list.length === 0) perCluster.push(null);
                else if (list.length === 1) perCluster.push(await faceFor(list[0], e));
                else perCluster.push(unknown('not-computed', `${list.length} faces drew this one cluster`));
              }
              const segs: { start: number; end: number; font: string | Unknown }[] = [];
              let pendingStart: number | null = null;
              perCluster.forEach((f, k) => {
                const cs = utf16ToCodepoint(plan.offsets, t.clusters[k].s), ce = utf16ToCodepoint(plan.offsets, t.clusters[k].e);
                if (f === null) { // no glyph (collapsed whitespace): joins the neighbouring segment
                  if (segs.length > 0) segs[segs.length - 1].end = ce; else pendingStart = pendingStart ?? cs;
                  return;
                }
                const last = segs[segs.length - 1];
                if (last && typeof f === 'string' && last.font === f) { last.end = ce; return; }
                segs.push({ start: pendingStart ?? cs, end: ce, font: f });
                pendingStart = null;
              });
              segments = segs.map((g) => ({ range: { start: base + g.start, end: base + g.end, unit: 'codepoint' }, font: g.font }));
            }
          }
          const nodeOut: Record<string, unknown> = {
            child_index: t.childIndex,
            joins_previous: t.joinsPrevious,
            range: rng(0, plan.offsets.length),
            content: t.data,
            font,
            faces: faceList,
            segments,
          };
          if (!plan.ok) {
            nodeOut.lines = unknown('unsupported-by-adapter', plan.why ?? '');
            nodeOut.clusters = unknown('unsupported-by-adapter', plan.why ?? '');
          } else {
            const br = baselineOf.get(key);
            const inv = invert(frames[frameOf[i]].cum)!;
            nodeOut.lines = plan.lines.map((ln, li) => {
              const firstS = utf16ToCodepoint(plan.offsets, t.clusters[ln.first].s);
              const lastE = utf16ToCodepoint(plan.offsets, t.clusters[ln.last].e);
              const b = br ? br.lines[li] : undefined;
              let baseline: number | Unknown;
              if (!b) baseline = unknown('not-computed', 'no baseline was requested for this line');
              else if ('baseline' in b) baseline = round6(apply(inv, { x: 0, y: b.baseline }).y);
              else baseline = unknown(b.unknown, b.detail);
              return {
                range: rng(firstS, lastE),
                box: rect(ln.box.x0, ln.box.y0, ln.box.x1, ln.box.y1),
                fragments: ln.fragments.map((r) => rect(r.x0, r.y0, r.x1, r.y1)),
                baseline,
              };
            });
            nodeOut.clusters = t.clusters.map((c, k) => ({
              range: rng(utf16ToCodepoint(plan.offsets, c.s), utf16ToCodepoint(plan.offsets, c.e)),
              rect: plan.clusterRect[k] ? rect(plan.clusterRect[k]!.x0, plan.clusterRect[k]!.y0, plan.clusterRect[k]!.x1, plan.clusterRect[k]!.y1) : unknown('not-applicable', 'the browser reported no rectangle (collapsed whitespace)'),
              line: plan.clusterLine[k],
            }));
          }
          nodes.push(nodeOut);
        }
        out.text = { content, offset_unit: 'codepoint', nodes };
      }
      elementsOut.push(out);
    }

    if (opts.fontsDir) {
      await mkdir(opts.fontsDir, { recursive: true });
      for (const [sha, bytes] of fontFiles) await writeFile(join(opts.fontsDir, `${sha}.${sniffSfntExtension(bytes)}`), bytes);
    }
    for (const f of failedFonts) warnings.push(`font response not readable: ${f.url} (${f.reason})`);

    const version = browser.version();
    const fragment: Record<string, unknown> = {
      format: FRAGMENT_FORMAT,
      source: { media: 'html', uri, sha256: docSha },
      adapter: {
        name: PKG.name, version: PKG.version, engine: `Chromium ${version}`, platform: `${process.platform} ${process.arch}`,
        playwright_core: PKG.dependencies['playwright-core'], node: process.version,
      },
      page: {
        viewport: { extent: rect(0, 0, snap.viewport.w, snap.viewport.h), unit: 'css-px' },
        document_size: { width: snap.documentSize.w, height: snap.documentSize.h },
        scroll: snap.scroll,
        device_pixel_ratio: snap.dpr,
        direction: snap.rootDirection,
        language: snap.rootLang,
        title: snap.title,
      },
      frames: frames.map((f) => ({ id: f.id, parent: f.parent, unit: f.unit, y_axis: f.y_axis, ...(f.direction ? { direction: f.direction } : {}), transform: f.transform })),
      fonts: [...faces.values()],
      elements: elementsOut,
      diagnostics: {
        warnings,
        marker: { restored: report.restored, detail: report.restoredDetail, inserted: report.markersInserted, strategy: opts.naiveMarker ? 'naive-span (testing only)' : 'isolated-custom-element' },
        skipped_text_nodes: snap.skippedTextNodes,
        system_font_index: systemIndex ? (systemIndex.ok ? { ok: true, source: systemIndex.source } : { ok: false, reason: systemIndex.reason }) : null,
        elapsed_ms: Date.now() - t0,
      },
    };
    return { fragment, fontFiles };
  } finally {
    await browser.close();
  }
}

type CdpNode = { nodeId: number; parentId?: number; nodeType: number; localName: string; nodeValue: string };

export async function writeFragment(path: string, fragment: Record<string, unknown>): Promise<void> {
  await mkdir(dirname(resolve(path)), { recursive: true });
  await writeFile(path, JSON.stringify(fragment, null, 1) + '\n');
}
