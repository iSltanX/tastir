// Functions evaluated inside the page. Each one is serialised with `Function.prototype.toString`
// by Playwright, so every function here must be entirely self-contained: no imports, no references to
// module-level values, only erasable TypeScript syntax (types are stripped by Node before `toString`).
//
// Two of them touch the DOM:
//   - `collectDom` and `collectFontFaceRules` only read.
//   - `measureBaselines` inserts and removes zero-size markers, one at a time, and proves it left the page as it found it.
//
// Isolation of the marker (the lessons of E4 and D2, ADR-0004):
//   E4: a page rule `span{position:absolute}` turned a `<span>` marker into an out-of-flow box.
//       The marker is therefore a custom element whose every property is set inline with `!important`
//       (an inline `!important` declaration outranks any author rule, `!important` or not).
//   D2: a marker placed directly in a flex container became a flex item, was blockified and centred.
//       Text that is a direct child of a flex, grid or similar container is therefore first wrapped
//       with the text itself in one temporary box (`all: unset`, so it behaves like the anonymous box
//       the browser would have made), and the marker goes inside that box next to the text.
//   In both cases the layout is measured with the marker present and compared with the layout without it.

export type RectArray = [number, number, number, number];

export type PageText = {
  childIndex: number;
  data: string;
  /** Range.getClientRects of the whole node (viewport coordinates, equal to page coordinates: scroll is 0). */
  rects: RectArray[];
  /** Extended grapheme clusters: UTF-16 offsets and the client rects of each. */
  clusters: { s: number; e: number; rects: RectArray[] }[];
  /**
   * True when nothing but comments (or empty text nodes) lies between this node and the previous
   * text node reported for the element: the browser shapes the two as one text. False otherwise: a
   * `<br>` ends that text, and across an element or a text node with no box (collapsed white space)
   * the browser may still shape with text the fragment does not carry, which is not modelled.
   */
  joinsPrevious: boolean;
};

export type PageElement = {
  index: number;
  domIndex: number;
  tag: string;
  namespace: string;
  parent: number;
  opaque: string | null;
  display: string;
  rect: RectArray;
  clientRects: RectArray[];
  /** Linear part [a, b, c, d] of the element's own CSS transform (transform, translate, rotate, scale); null: none. */
  ownLinear: [number, number, number, number] | null;
  /** The element's own transform is not a 2D one (3D rotation, matrix3d): the page cannot be described by affine frames there. */
  own3d: boolean;
  padBox: { l: number; t: number; w: number; h: number };
  computed: Record<string, string>;
  lang: string | null;
  anchor: { selector: string; unique: boolean };
  stack: {
    position: string;
    zIndex: string;
    float: string;
    parentDisplay: string;
    creates: string | null;
  };
  clipsDescendants: boolean;
  /** The axes it clips on: `overflow: clip` on one axis leaves the other alone. */
  clipsX: boolean;
  clipsY: boolean;
  /** The CSS `zoom` in force on the element (its own times its ancestors'): computed lengths do not include it, boxes do. */
  zoom: number;
  cbForAbs: boolean;
  cbForFixed: boolean;
  opacity: number;
  generated: string[];
  texts: PageText[];
};

export type PageSnapshot = {
  viewport: { w: number; h: number };
  documentSize: { w: number; h: number };
  dpr: number;
  scroll: { x: number; y: number };
  rootDirection: string;
  rootLang: string | null;
  title: string;
  elements: PageElement[];
  skippedTextNodes: number;
};

export function collectDom(): PageSnapshot {
  const XHTML = 'http://www.w3.org/1999/xhtml';
  const SKIP = new Set([
    'head', 'script', 'style', 'meta', 'link', 'title', 'base', 'template', 'noscript', 'datalist',
    'param', 'source', 'track', 'area', 'slot',
  ]);
  // Elements whose children are painted by the engine itself (not by the DOM tree under them).
  const OPAQUE = new Set(['svg', 'math', 'canvas', 'iframe', 'object', 'embed', 'video', 'audio', 'select', 'textarea', 'input', 'img', 'picture']);
  const COMPUTED = [
    'font-family', 'font-size', 'font-weight', 'font-style', 'font-stretch', 'font-variation-settings',
    'font-feature-settings', 'font-kerning', 'font-optical-sizing', 'font-language-override',
    'font-variant-caps', 'font-variant-ligatures', 'font-variant-numeric', 'font-variant-east-asian',
    'font-synthesis-weight', 'font-synthesis-style', 'font-size-adjust',
    'line-height', 'letter-spacing', 'word-spacing', 'text-align', 'text-align-last', 'text-indent',
    'text-transform', 'text-rendering', 'text-decoration-line', 'text-overflow', 'white-space',
    'overflow-wrap', 'word-break', 'hyphens', 'tab-size',
    'direction', 'unicode-bidi', 'writing-mode', 'text-orientation',
    'display', 'position', 'float', 'z-index', 'overflow-x', 'overflow-y', 'visibility', 'opacity',
    'transform', 'transform-origin', 'box-sizing', 'contain',
    'width', 'height', 'min-width', 'min-height', 'max-width', 'max-height',
    'margin-top', 'margin-right', 'margin-bottom', 'margin-left',
    'padding-top', 'padding-right', 'padding-bottom', 'padding-left',
    'border-top-width', 'border-right-width', 'border-bottom-width', 'border-left-width',
    'color', 'background-color', 'background-image',
  ];
  const num = (v: string) => { const n = parseFloat(v); return Number.isFinite(n) ? n : 0; };
  const rectArr = (r: DOMRect | DOMRectReadOnly): RectArray => [r.left, r.top, r.right, r.bottom];
  const rectsOf = (rg: Range): RectArray[] => Array.from(rg.getClientRects()).map(rectArr);

  // At once, whatever `scroll-behavior` says: a smooth scroll would still be under way below.
  window.scrollTo({ left: 0, top: 0, behavior: 'instant' });
  const root = document.documentElement;
  const all = Array.from(document.querySelectorAll('*'));
  const domIndexOf = new Map<Element, number>();
  all.forEach((e, i) => domIndexOf.set(e, i));

  // --- unique CSS selector (ids are used only when document-unique) ---
  const esc = (s: string) => (window.CSS && CSS.escape ? CSS.escape(s) : s.replace(/[^a-zA-Z0-9_-]/g, (c) => '\\' + c));
  const matchesOnly = (sel: string, el: Element) => {
    try { const f = document.querySelectorAll(sel); return f.length === 1 && f[0] === el; } catch { return false; }
  };
  const step = (el: Element, mode: 'type' | 'child') => {
    const parent = el.parentElement;
    const tag = el.localName;
    if (!parent) return tag;
    if (mode === 'type') {
      const same = Array.from(parent.children).filter((c) => c.localName === tag);
      return same.length === 1 ? tag : `${tag}:nth-of-type(${same.indexOf(el) + 1})`;
    }
    return `${tag}:nth-child(${Array.from(parent.children).indexOf(el) + 1})`;
  };
  const anchorOf = (el: Element): { selector: string; unique: boolean } => {
    for (const mode of ['type', 'child'] as const) {
      const parts: string[] = [];
      let cur: Element | null = el;
      while (cur) {
        if (cur.id && matchesOnly('#' + esc(cur.id), cur)) { parts.unshift('#' + esc(cur.id)); break; }
        parts.unshift(step(cur, mode));
        if (cur === root) break;
        cur = cur.parentElement;
      }
      const sel = parts.join(' > ');
      if (matchesOnly(sel, el)) return { selector: sel, unique: true };
    }
    return { selector: el.localName, unique: false };
  };

  const hasTransformLike = (cs: CSSStyleDeclaration) =>
    cs.transform !== 'none' || (cs.getPropertyValue('translate') || 'none') !== 'none' ||
    (cs.getPropertyValue('rotate') || 'none') !== 'none' || (cs.getPropertyValue('scale') || 'none') !== 'none' ||
    (cs.perspective || 'none') !== 'none';
  const willChange = (cs: CSSStyleDeclaration) => (cs.willChange || '').split(',').map((s) => s.trim());
  const containTokens = (cs: CSSStyleDeclaration) => (cs.getPropertyValue('contain') || 'none').split(/\s+/);
  const containsLayoutOrPaint = (cs: CSSStyleDeclaration) =>
    containTokens(cs).some((t) => ['layout', 'paint', 'strict', 'content'].includes(t));

  const createsStackingContext = (el: Element, cs: CSSStyleDeclaration, parentCs: CSSStyleDeclaration | null): string | null => {
    if (el === root) return 'root';
    const pos = cs.position;
    if (pos === 'fixed' || pos === 'sticky') return 'position-' + pos;
    if ((pos === 'absolute' || pos === 'relative') && cs.zIndex !== 'auto') return 'z-index';
    if (parentCs && /(^|-)(flex|grid)$|^-webkit-(inline-)?box$/.test(parentCs.display) && cs.zIndex !== 'auto') return 'flex-grid-item-z-index';
    if (num(cs.opacity) < 1) return 'opacity';
    if (cs.mixBlendMode !== 'normal') return 'mix-blend-mode';
    if (hasTransformLike(cs)) return 'transform';
    if ((cs.filter || 'none') !== 'none') return 'filter';
    if ((cs.getPropertyValue('backdrop-filter') || 'none') !== 'none') return 'backdrop-filter';
    if ((cs.clipPath || 'none') !== 'none') return 'clip-path';
    if ((cs.getPropertyValue('mask-image') || 'none') !== 'none') return 'mask';
    if (cs.isolation === 'isolate') return 'isolation';
    if (willChange(cs).some((t) => ['opacity', 'transform', 'filter', 'perspective', 'clip-path', 'mask', 'isolation', 'z-index', 'position', 'backdrop-filter', 'translate', 'rotate', 'scale'].includes(t))) return 'will-change';
    if (containTokens(cs).some((t) => ['layout', 'paint', 'strict', 'content'].includes(t))) return 'contain';
    const ct = cs.getPropertyValue('container-type');
    if (ct && ct !== 'normal') return 'container-type';
    const vt = cs.getPropertyValue('view-transition-name');
    if (vt && vt !== 'none') return 'view-transition-name';
    return null;
  };

  const seg: { segment(s: string): Iterable<{ index: number; segment: string }> } | null =
    typeof Intl !== 'undefined' && (Intl as any).Segmenter ? new (Intl as any).Segmenter(undefined, { granularity: 'grapheme' }) : null;

  const elements: PageElement[] = [];
  let skippedTextNodes = 0;

  const visit = (el: Element, parentIndex: number, parentCs: CSSStyleDeclaration | null) => {
    const tag = el.localName;
    if (SKIP.has(tag) && el.namespaceURI === XHTML) return;
    const cs = getComputedStyle(el);
    if (cs.display === 'none') return;
    if (cs.display === 'contents') {
      // No box of its own: its children are laid out in its parent's, and so is its text, which is reported on it.
      const texts = textsOf(el);
      if (texts.some((t) => /\S/.test(t.data))) {
        const elem = describe(el, cs, parentIndex, parentCs);
        elem.texts = texts;
        elements.push(elem);
      }
      for (const c of Array.from(el.children)) visit(c, parentIndex, parentCs);
      return;
    }
    const elem = describe(el, cs, parentIndex, parentCs);
    elements.push(elem);
    if (!elem.opaque) {
      elem.texts = textsOf(el);
      for (const c of Array.from(el.children)) visit(c, elem.index, cs);
    }
  };

  /** What the browser says of one element, its text apart. */
  const describe = (el: Element, cs: CSSStyleDeclaration, parentIndex: number, parentCs: CSSStyleDeclaration | null): PageElement => {
    const tag = el.localName;
    const index = elements.length;
    const opaque = OPAQUE.has(tag) ? tag : null;
    const display = cs.display;
    const r = el.getBoundingClientRect();
    const inlineNonAtomic = display === 'inline' && el.namespaceURI === XHTML && !opaque;
    const clientRects = inlineNonAtomic ? Array.from(el.getClientRects()).map(rectArr) : [];

    // The linear part of the element's own transform, from the CSS (exact: it does not depend on any size).
    let ownLinear: [number, number, number, number] | null = null;
    let own3d = false;
    if (!inlineNonAtomic) {
      let m = new DOMMatrix();
      let any = false;
      const rot = (cs.getPropertyValue('rotate') || 'none').trim();
      if (rot !== 'none') {
        const toks = rot.split(/\s+/);
        const ang = toks[toks.length - 1];
        const v = parseFloat(ang);
        const deg = /rad$/.test(ang) ? (v * 180) / Math.PI : /turn$/.test(ang) ? v * 360 : /grad$/.test(ang) ? v * 0.9 : v;
        if (toks.length === 4 && !(toks[0] === '0' && toks[1] === '0' && toks[2] === '1')) own3d = true;
        if (toks.length === 2 && toks[0] !== 'z') own3d = true;
        m = m.rotate(deg);
        any = true;
      }
      const sc = (cs.getPropertyValue('scale') || 'none').trim();
      if (sc !== 'none') {
        const p = sc.split(/\s+/).map(parseFloat);
        if (p.length > 2 && p[2] !== 1) own3d = true;
        m = m.scale(p[0], p.length > 1 ? p[1] : p[0]);
        any = true;
      }
      if (cs.transform !== 'none') {
        const t = new DOMMatrix(cs.transform);
        if (!t.is2D) own3d = true;
        m = m.multiply(t);
        any = true;
      }
      if (any) ownLinear = [m.a, m.b, m.c, m.d];
    }
    const computed: Record<string, string> = {};
    for (const p of COMPUTED) computed[p] = cs.getPropertyValue(p);
    const generated: string[] = [];
    for (const pseudo of ['::before', '::after', '::marker', '::first-line', '::first-letter']) {
      const c = getComputedStyle(el, pseudo).content;
      if (c && c !== 'none' && c !== 'normal') generated.push(pseudo);
    }
    const langEl = el.closest('[lang]');
    const contained = ['paint', 'strict', 'content'].some((t) => containTokens(cs).includes(t));
    const canClip = !inlineNonAtomic && el !== root && cs.display !== 'contents';
    const clipsX = canClip && (cs.overflowX !== 'visible' || contained);
    const clipsY = canClip && (cs.overflowY !== 'visible' || contained);
    const wc = willChange(cs);
    const transformish = hasTransformLike(cs) || wc.some((t) => ['transform', 'perspective', 'filter', 'translate', 'rotate', 'scale'].includes(t));
    const filterish = (cs.filter || 'none') !== 'none' || (cs.getPropertyValue('backdrop-filter') || 'none') !== 'none';
    return {
      index, domIndex: domIndexOf.get(el)!, tag, namespace: el.namespaceURI || '', parent: parentIndex, opaque, display,
      rect: rectArr(r), clientRects, ownLinear, own3d,
      padBox: { l: (el as HTMLElement).clientLeft || 0, t: (el as HTMLElement).clientTop || 0, w: (el as HTMLElement).clientWidth || 0, h: (el as HTMLElement).clientHeight || 0 },
      computed, lang: langEl ? langEl.getAttribute('lang') : null, anchor: anchorOf(el),
      stack: { position: cs.position, zIndex: cs.zIndex, float: cs.cssFloat, parentDisplay: parentCs ? parentCs.display : '', creates: createsStackingContext(el, cs, parentCs) },
      clipsDescendants: clipsX || clipsY, clipsX, clipsY,
      zoom: (el as any).currentCSSZoom ?? 1,
      cbForAbs: cs.position !== 'static' || transformish || filterish || containsLayoutOrPaint(cs),
      cbForFixed: transformish || filterish || containsLayoutOrPaint(cs),
      opacity: num(cs.opacity), generated, texts: [],
    };
  };

  /** The text nodes of an element that the browser laid out, with the rectangles of their clusters. */
  const textsOf = (el: Element): PageText[] => {
    const texts: PageText[] = [];
    const kids = Array.from(el.childNodes);
    let lastText = -1; // child index of the previous text node reported, -1 for none
    kids.forEach((n, ci) => {
      if (n.nodeType === 3) {
        const t = n as Text;
        if (t.data.length === 0) return;
        const rg = document.createRange();
        rg.selectNodeContents(t);
        const rects = rectsOf(rg).filter((q) => q[2] - q[0] > 0 || q[3] - q[1] > 0);
        if (rects.length === 0) { skippedTextNodes++; return; }
        const clusters: PageText['clusters'] = [];
        const pieces = seg ? Array.from(seg.segment(t.data)) : Array.from(t.data).map((ch, i) => ({ index: i, segment: ch }));
        let pos = 0;
        for (const p of pieces) {
          const s = (p as any).index !== undefined && seg ? (p as any).index : pos;
          const e = s + (p as any).segment.length;
          pos = e;
          rg.setStart(t, s);
          rg.setEnd(t, e);
          clusters.push({ s, e, rects: rectsOf(rg) });
        }
        const between = kids.slice(lastText + 1, ci);
        const joinsPrevious = lastText >= 0
          && between.every((k) => k.nodeType === 8 || (k.nodeType === 3 && (k as Text).data.length === 0));
        lastText = ci;
        // A surrogate without its pair is drawn as U+FFFD, and is no character a document can hold. Offsets stay the same.
        texts.push({ childIndex: ci, data: (t.data as any).toWellFormed(), rects, clusters, joinsPrevious });
      }
    });
    return texts;
  };
  visit(root, -1, null);

  return {
    viewport: { w: window.innerWidth, h: window.innerHeight },
    documentSize: { w: root.scrollWidth, h: root.scrollHeight },
    dpr: window.devicePixelRatio,
    scroll: { x: window.scrollX, y: window.scrollY },
    rootDirection: getComputedStyle(root).direction,
    rootLang: root.getAttribute('lang'),
    title: document.title,
    elements,
    skippedTextNodes,
  };
}

export type BaselineRequest = {
  domIndex: number;
  childIndex: number;
  /**
   * Per line, the UTF-16 offsets to try for the marker, best first (right after the last visible character; after the
   * line's trailing whitespace; before the first visible character). Null: the line has no visible character.
   */
  ends: (number[] | null)[];
  /** Vertical band [top, bottom] of each line from the text rects, to check where the marker landed. */
  bands: [number, number][];
  /** Vertical bands of the text node's client rects before any change: [top, bottom] per band. */
  textBands: [number, number][];
  /**
   * Clusters whose rectangle must be unchanged by the marker (the first and the last visible cluster of every line):
   * UTF-16 start, end and page-space rect [left, top, right, bottom] before any change. Whitespace is left out on
   * purpose: a space that hangs at the end of a line is measured differently once an inline box follows the word.
   */
  probes: [number, number, RectArray][];
};

export type BaselineResult = {
  domIndex: number;
  childIndex: number;
  wrapped: boolean;
  lines: ({ baseline: number } | { unknown: string; detail: string })[];
};

export type BaselineReport = {
  results: BaselineResult[];
  restored: boolean;
  restoredDetail: string;
  markersInserted: number;
};

export function measureBaselines(input: { requests: BaselineRequest[]; options: { naive: boolean } }): BaselineReport {
  const { requests, options } = input;
  const TOL = 1e-3;
  const root = document.documentElement;
  const all = Array.from(document.querySelectorAll('*'));
  const before = root.outerHTML;
  const wrapDisplay = /^(inline-)?(flex|grid)$|^-webkit-(inline-)?box$|^ruby|^(inline-)?table$|^table-(row|row-group|header-group|footer-group|column|column-group)$|^math/;
  let inserted = 0;

  const fingerprint = () => all.map((e) => { const b = e.getBoundingClientRect(); return [b.left, b.top, b.right, b.bottom]; });
  const same = (a: number[][], b: number[][]) => a.length === b.length && a.every((r, i) => r.every((v, k) => Math.abs(v - b[i][k]) <= TOL));
  const baseFp = fingerprint();

  const makeMarker = () => {
    if (options.naive) {
      // Deliberately faulty (negative control of the test-suite): the very mistakes of E4 and D2.
      const s = document.createElement('span');
      s.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline';
      return s;
    }
    const m = document.createElement('tastir-mark');
    const props: [string, string][] = [
      ['display', 'inline-block'], ['position', 'static'], ['float', 'none'], ['width', '0'], ['height', '0'],
      ['margin', '0'], ['padding', '0'], ['border', '0'], ['vertical-align', 'baseline'], ['overflow', 'visible'],
      ['contain', 'none'], ['transform', 'none'], ['opacity', '1'], ['visibility', 'visible'],
    ];
    m.style.setProperty('all', 'initial', 'important');
    for (const [k, v] of props) m.style.setProperty(k, v, 'important');
    return m;
  };
  const makeWrapper = () => {
    const w = document.createElement('tastir-wrap');
    w.style.setProperty('all', 'unset', 'important');
    w.style.setProperty('display', 'block', 'important');
    return w;
  };
  const bandsOf = (rects: number[][]) => {
    const m = new Map<string, [number, number, number, number]>();
    for (const q of rects) {
      if (q[2] - q[0] === 0 && q[3] - q[1] === 0) continue;
      const k = q[1].toFixed(3) + '|' + q[3].toFixed(3);
      const cur = m.get(k);
      if (!cur) m.set(k, [q[1], q[3], q[0], q[2]]);
      else { cur[2] = Math.min(cur[2], q[0]); cur[3] = Math.max(cur[3], q[2]); }
    }
    return Array.from(m.values()).sort((a, b) => a[0] - b[0] || a[2] - b[2]);
  };

  const results: BaselineResult[] = [];
  for (const req of requests) {
    const el = all[req.domIndex] as HTMLElement;
    const text = el.childNodes[req.childIndex] as Text;
    const original = text.data;
    // The box the text is laid out in: an element with `display: contents` has none.
    let holder: Element = el;
    while (getComputedStyle(holder).display === 'contents' && holder.parentElement) holder = holder.parentElement;
    const wrapped = !options.naive && wrapDisplay.test(getComputedStyle(holder).display);
    const res: BaselineResult = { domIndex: req.domIndex, childIndex: req.childIndex, wrapped, lines: [] };
    req.ends.forEach((candidates, li) => {
      if (candidates === null) { res.lines.push({ unknown: 'not-applicable', detail: 'the line has no visible character to anchor a marker to' }); return; }
      const failures: string[] = [];
      for (const end of candidates) {
        let wrapper: HTMLElement | null = null;
        let tail: Text | null = null;
        const marker = makeMarker();
        let outcome: { baseline: number } | { fail: string };
        try {
          if (wrapped) { wrapper = makeWrapper(); el.insertBefore(wrapper, text); wrapper.appendChild(text); }
          if (options.naive) {
            el.appendChild(marker);
          } else {
            tail = end < original.length ? text.splitText(end) : null;
            text.after(marker);
          }
          inserted++;
          const baseline = marker.getBoundingClientRect().bottom;
          // 1. Did the page keep its layout with the marker present?
          const withMarker = all.map((e) => { const b = e.getBoundingClientRect(); return [b.left, b.top, b.right, b.bottom]; });
          let perturbed = !same(withMarker, baseFp);
          let why = perturbed ? 'an element of the page moved' : '';
          // 2. Did the text itself keep its lines (same vertical bands) and its visible clusters (same rectangles)?
          if (!perturbed && !options.naive) {
            const rg = document.createRange();
            rg.setStart(text, 0);
            const last = tail || text;
            rg.setEnd(last, last.data.length);
            const bands = bandsOf(Array.from(rg.getClientRects()).map((r) => [r.left, r.top, r.right, r.bottom]));
            const exp = req.textBands;
            perturbed = bands.length !== exp.length || bands.some((b, i) => Math.abs(b[0] - exp[i][0]) > TOL || Math.abs(b[1] - exp[i][1]) > TOL);
            if (perturbed) why = 'the lines of the text changed';
            for (const [ps, pe, pr] of req.probes) {
              if (perturbed) break;
              const head = text.data.length;
              const r2 = document.createRange();
              if (pe <= head) { r2.setStart(text, ps); r2.setEnd(text, pe); }
              else if (ps >= head && tail) { r2.setStart(tail, ps - head); r2.setEnd(tail, pe - head); }
              else { perturbed = true; why = 'a cluster straddles the marker'; break; }
              const rs = Array.from(r2.getClientRects());
              if (rs.length === 0) { perturbed = true; why = 'a visible cluster lost its rectangle'; break; }
              const u = [Math.min(...rs.map((q) => q.left)), Math.min(...rs.map((q) => q.top)), Math.max(...rs.map((q) => q.right)), Math.max(...rs.map((q) => q.bottom))];
              if (u.some((v, k) => Math.abs(v - pr[k]) > TOL)) { perturbed = true; why = `the cluster at ${ps} moved (${u.map((v, k) => (v - pr[k]).toFixed(3)).join(',')})`; }
            }
          }
          const band = req.bands[li];
          if (perturbed) outcome = { fail: `at offset ${end} the marker changed the layout (${why})` };
          else if (!(baseline >= band[0] - TOL && baseline <= band[1] + TOL)) outcome = { fail: `at offset ${end} the marker landed outside its line (baseline ${baseline}, line band ${band[0]}..${band[1]})` };
          else outcome = { baseline };
        } catch (err) {
          outcome = { fail: `at offset ${end} the marker could not be inserted: ${String(err)}` };
        } finally {
          marker.remove();
          if (tail) { text.appendData(tail.data); tail.remove(); }
          if (wrapper) { el.insertBefore(text, wrapper); wrapper.remove(); }
        }
        if ('baseline' in outcome) { res.lines.push({ baseline: outcome.baseline }); return; }
        failures.push(outcome.fail);
        if (options.naive) break;
      }
      res.lines.push({ unknown: 'adapter-perturbed', detail: 'no marker position left the layout unchanged and on its line: ' + failures.join('; ') });
    });
    results.push(res);
  }
  const after = root.outerHTML;
  const afterFp = fingerprint();
  const markup = before === after;
  const layout = same(baseFp, afterFp);
  return {
    results,
    restored: markup && layout,
    restoredDetail: markup && layout ? 'markup and layout identical' : `${markup ? '' : 'markup differs; '}${layout ? '' : 'layout differs'}`,
    markersInserted: inserted,
  };
}

export type FontFaceRule = {
  family: string;
  weight: string;
  style: string;
  stretch: string;
  unicodeRange: string;
  src: string;
  /** The addresses `src` names, resolved against the style sheet. */
  urls: string[];
  sheet: string | null;
};

export function collectFontFaceRules(): { rules: FontFaceRule[]; inaccessibleSheets: number } {
  const rules: FontFaceRule[] = [];
  let inaccessibleSheets = 0;
  const urlsOf = (src: string, sheet: string | null) => {
    const out: string[] = [];
    for (const m of src.matchAll(/url\(\s*(?:"([^"]*)"|'([^']*)'|([^)\s]*))\s*\)/g)) {
      try { out.push(new URL(m[1] ?? m[2] ?? m[3] ?? '', sheet || document.baseURI).href); } catch { /* not an address */ }
    }
    return out;
  };
  const walk = (list: CSSRuleList, sheet: string | null) => {
    for (const r of Array.from(list)) {
      if (r instanceof CSSFontFaceRule) {
        const s = r.style;
        rules.push({
          family: s.getPropertyValue('font-family').replace(/^["']|["']$/g, ''),
          // A descriptor the rule leaves out is `auto` (CSS Fonts 4 §4.4): the file's own range.
          weight: s.getPropertyValue('font-weight') || 'auto',
          style: s.getPropertyValue('font-style') || 'auto',
          stretch: s.getPropertyValue('font-stretch') || 'auto',
          unicodeRange: s.getPropertyValue('unicode-range') || '',
          src: s.getPropertyValue('src'),
          urls: urlsOf(s.getPropertyValue('src'), sheet),
          sheet,
        });
      } else if (r instanceof CSSImportRule) {
        try { if (r.styleSheet) walk(r.styleSheet.cssRules, r.styleSheet.href); } catch { inaccessibleSheets++; }
      } else if ((r as CSSGroupingRule).cssRules) {
        try { walk((r as CSSGroupingRule).cssRules, sheet); } catch { inaccessibleSheets++; }
      }
    }
  };
  for (const sh of Array.from(document.styleSheets)) {
    try { walk(sh.cssRules, sh.href); } catch { inaccessibleSheets++; }
  }
  return { rules, inaccessibleSheets };
}

export type WrapRequest = { domIndex: number; childIndex: number; clusters: [number, number][]; firstId: number };

/**
 * For text drawn with more than one face: wraps every cluster of the node in its own inline element, so that the
 * browser can be asked which face drew each one (CDP answers per node). Used only for that question; the page is
 * restored by `unwrapClusters` right after and compared with its `outerHTML` as it was before.
 */
export function wrapClusters(reqs: WrapRequest[]): { count: number } {
  const all = Array.from(document.querySelectorAll('*'));
  const reg: { el: Element; original: Text; spans: HTMLElement[] }[] = [];
  (window as any).__tastirSegs = { before: document.documentElement.outerHTML, reg };
  let count = 0;
  // Resolve every target text node before changing anything: wrapping one text node replaces it with
  // several nodes, which shifts the child indices of the element's later text nodes (an <li> with text,
  // a <span>, then text again: found by the M2 gate deck).
  const targets = reqs.map((r) => {
    const node = all[r.domIndex].childNodes[r.childIndex];
    if (!node || node.nodeType !== Node.TEXT_NODE) throw new Error(`wrapClusters: child ${r.childIndex} of element ${r.domIndex} is not a text node`);
    return node as Text;
  });
  for (const [i, r] of reqs.entries()) {
    const el = all[r.domIndex];
    const text = targets[i];
    const data = text.data;
    const spans: HTMLElement[] = [];
    const frag = document.createDocumentFragment();
    r.clusters.forEach(([s, e], k) => {
      const sp = document.createElement('tastir-seg');
      sp.setAttribute('data-tastir-seg', String(r.firstId + k));
      sp.style.setProperty('all', 'unset', 'important');
      sp.style.setProperty('display', 'inline', 'important');
      sp.appendChild(document.createTextNode(data.slice(s, e)));
      spans.push(sp);
      frag.appendChild(sp);
      count++;
    });
    el.replaceChild(frag, text);
    reg.push({ el, original: text, spans });
  }
  // The browser answers "which face drew this node" from the layout: make sure the layout exists for the new nodes.
  for (const r of reg) for (const sp of r.spans) sp.getBoundingClientRect();
  return { count };
}

export function unwrapClusters(): { restored: boolean } {
  const st = (window as any).__tastirSegs as { before: string; reg: { el: Element; original: Text; spans: HTMLElement[] }[] } | undefined;
  if (!st) return { restored: true };
  for (const r of st.reg) {
    r.el.insertBefore(r.original, r.spans[0]);
    for (const s of r.spans) s.remove();
  }
  delete (window as any).__tastirSegs;
  return { restored: document.documentElement.outerHTML === st.before };
}
