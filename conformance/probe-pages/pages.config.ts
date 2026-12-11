// What each hostile page is for, and which of its elements the saved expectation records.
// Read by probe/tools/draft-expected.ts (to draft an expectation) and documented in README.md; the test runner
// reads only the saved files in expected/ so that a file is a complete statement on its own.

export type PageConfig = {
  file?: string;
  viewport?: { width: number; height: number };
  dpr?: number;
  systemFonts?: boolean;
  selectors: string[];
  purpose: string;
  provenance: string;
  tolerance: Record<string, { value: number; unit: string; reason: string }>;
  extra?: Record<string, unknown>;
};

const TOL_LAYOUT = {
  value: 0.001, unit: 'css-px',
  reason: 'Chromium lays out in LayoutUnit (1/64 px) and the pinned build gives the same value every run; 0.001 only absorbs the six-decimal rounding of the inverse frame maps',
};
const TOL_BASELINE = {
  value: 0.001, unit: 'css-px',
  reason: 'a baseline is the bottom edge of a zero-size marker, a LayoutUnit multiple (1/64 px); 0.001 absorbs the six-decimal rounding only',
};
const TOL = { layout: TOL_LAYOUT, baseline: TOL_BASELINE };

/** hhea.ascent per unitsPerEm of the bundled fonts, read with fontTools 4.69.1: the independent source of the "baseline = line top + rounded ascent" check. */
export const ASCENT = {
  IBMPlexSansArabic: { units: 1085, units_per_em: 1000 },
  IBMPlexSans: { units: 1025, units_per_em: 1000 },
  'NotoSansArabic-Regular': { units: 1374, units_per_em: 1000 },
  ProbeDataSubset: { units: 1025, units_per_em: 1000 },
};
const INDEPENDENT = {
  baseline_from_font_metrics: {
    rule: 'for a text node drawn with ONE face, baseline = top of its line box + round(ascent × font-size / unitsPerEm); Chromium rounds the ascent of the font it draws with to whole pixels and positions the content area of the text on the baseline accordingly',
    source: 'hhea.ascent / head.unitsPerEm of conformance/fonts/*.otf|ttf (fontTools 4.69.1); confirmed against the D2 saved baselines (15 for Plex Arabic 14px, 22 for 20px)',
    ascent: ASCENT,
  },
};

export const PAGES: Record<string, PageConfig> = {
  'abs-span': {
    selectors: ['#ar', '#la', '#ar-marks', '#ar-one'],
    purpose: 'E4: a page rule makes every span position:absolute. A marker that is a span measures the static position of an out-of-flow box instead of the baseline.',
    provenance: 'the texts, fonts and sizes of the E4 probe; line boxes and baselines equal e4-browser.json cases c6 (32px), c40 (48px), c1 (16px), c15 (120px) after subtracting this page offsets (verified exactly); baselines match the independent ascent rule',
    tolerance: TOL,
    extra: { invariants: ['all'], independent: INDEPENDENT, negative_control: { naive_marker: 'the span marker of E4 must give a wrong baseline or none on this page' } },
  },
  'flex-direct': {
    selectors: ['#b-ar', '#b-ar2', '#b-la', '#g'],
    purpose: 'D2: the label is a direct child of an inline-flex (and a grid) container, so a marker next to it becomes a flex item and is centred. The probe must wrap text and marker together.',
    provenance: 'baselines match the independent ascent rule; #b-ar2 repeats the D2 button plex_ar-14-3 (Plex Arabic 14px, تسجيل الدخول): same width 116.5625, run width 80.5625 and baseline 42.5 as in probe.json (verified exactly)',
    tolerance: TOL,
    extra: { invariants: ['all'], independent: INDEPENDENT, negative_control: { naive_marker: 'the span marker appended to the flex container must give a wrong baseline on this page' } },
  },
  'rtl-page': {
    selectors: ['#title', '#note', '#latin', '#inner'],
    purpose: 'A page whose root direction is rtl: boxes anchored at the right, an LTR block inside it, an RTL span inside the LTR block.',
    provenance: 'layout values follow from the CSS (width 800px body, 40px right margin, 300px blocks); text boxes are Chromium 159 measurements; baselines match the independent ascent rule',
    tolerance: TOL,
    extra: { invariants: ['all'], independent: INDEPENDENT },
  },
  'bidi-line': {
    selectors: ['#rtl', '#ltr'],
    purpose: 'Arabic, Latin and digits in one line, in an RTL and in an LTR paragraph: one logical line, several visual fragments; ranges in code points.',
    provenance: 'Chromium 159 measurements; the invariants (partition of the text, cluster tiling inside the line, baseline rule) are independent of them',
    tolerance: TOL,
    extra: { invariants: ['all'], independent: INDEPENDENT },
  },
  'arabic-wrap': {
    selectors: ['#plex', '#noto', '#inline', '#span', '#latin'],
    purpose: 'Vocalised Arabic wrapping over several lines in two fonts, an inline element split across two lines, and Latin text for comparison.',
    provenance: 'Chromium 159 measurements; line pitch equals line-height (22px × 1.7 = 37.4px) which is independent of the font; baselines match the independent ascent rule',
    tolerance: TOL,
    extra: { invariants: ['all', 'line-pitch'], line_pitch: { selectors: ['#plex', '#noto', '#latin'], note: 'consecutive baselines differ by line-height' }, independent: INDEPENDENT },
  },
  'br-break': {
    selectors: ['#plex', '#noto', '#latin', '#comment', '#adjacent', '#latin-comment', '#empty-node'],
    purpose: 'A <br> with no space around it, between two Arabic letters that join on both sides: two text nodes of one element, one line each, which the browser does not join (the forced break ends the text it shapes); in two Arabic fonts, and Latin for comparison. And two text nodes with only a comment between them, or none, or only an empty text node (appended by a script), on one line, which the browser does join: the probe says so (joins_previous).',
    provenance: 'Chromium 159 measurements; line pitch equals line-height (24px × 1.6 = 38.4px), independent of the font; baselines match the independent ascent rule',
    tolerance: TOL,
    extra: { invariants: ['all', 'line-pitch'], line_pitch: { selectors: ['#plex', '#noto', '#latin'], note: 'consecutive baselines differ by line-height' }, independent: INDEPENDENT },
  },
  'transform-scale': {
    selectors: ['#scaled', '#inner', '#plain'],
    purpose: 'A transformed subtree (scale 1.5): its own frame, everything inside in that frame\'s units.',
    provenance: 'the frame transform follows from the CSS (scale 1.5 at left 100, top 50); every value inside the frame must equal the same page without the transform (transform-scale.ref.html)',
    tolerance: TOL,
    extra: { invariants: ['all'], independent: INDEPENDENT, equals_reference: { page: 'pages/transform-scale.ref.html', selectors: ['#scaled', '#inner'], note: 'layout, text lines, clusters and baselines inside the transformed frame equal those of the untransformed page' } },
  },
  'letter-spacing': {
    selectors: ['#la-0', '#la-4', '#ar-0', '#ar-4'],
    purpose: 'letter-spacing: the Latin clusters widen by exactly the spacing; the computed value is reported verbatim.',
    provenance: 'Chromium 159 measurements; the +4px per cluster of the Latin line is checked as an invariant against the line without spacing',
    tolerance: TOL,
    extra: { invariants: ['all', 'letter-spacing-widens-clusters'], independent: INDEPENDENT },
  },
  astral: {
    selectors: ['#astral', '#astral-ar', '#family'],
    purpose: 'Code points outside the BMP (UTF-16 surrogate pairs) and a ZWJ sequence: offsets in code points, no cut pair, faces attributed per cluster.',
    provenance: 'the code point counts follow from the Unicode of the texts (A𝒳B 😀 ج = 7, شكرا 😀 لكم 𝒳 = 12, a + family(5) + b = 7); the UTF-16 lengths are 9, 14 and 9 and must never appear',
    tolerance: TOL,
    extra: { invariants: ['all'], code_points: { '#astral': 7, '#astral-ar': 12, '#family': 7 }, independent: INDEPENDENT },
  },
  'split-text': {
    selectors: ['#split', '#named'],
    purpose: 'Two text nodes of one element each drawn by several faces (the probe wraps the clusters of both: wrapping the first must not shift the index of the second), and a variable web font drawn at a named instance (reported as NotoSansArabic-Bold): it must resolve to the downloaded file.',
    provenance: 'found by the M2 gate deck (demos/m2-slides): the probe crashed on the first, and left the second unresolved; the face of #named is the committed NotoSansArabic.ttf (its SHA-256 in conformance/fonts/README.md)',
    tolerance: TOL,
    extra: { invariants: ['all'], independent: INDEPENDENT },
  },
  webfonts: {
    selectors: ['#woff2', '#woff', '#data'],
    purpose: 'Web font bytes by format (WOFF2, WOFF, data: URL): SHA-256 over the received bytes, the face matched by PostScript name.',
    provenance: 'the SHA-256 of each file is the one of the committed file (shasum -a 256 conformance/probe-pages/fonts/*), and of the data URL payload decoded',
    tolerance: TOL,
    extra: { invariants: ['all'], independent: INDEPENDENT },
  },
  'marker-sensitive': {
    selectors: ['#sensitive', '#s1', '#s2', '#stable', '#sensitive-ar', '#a1', '#a2', '#stable-ar'],
    purpose: 'A page whose layout reacts to an inserted element: the baseline of the affected line must be an explicit unknown with a reason, the others known.',
    provenance: 'the unknown follows from the CSS: #sensitive > span:first-child loses its margin when a marker precedes it',
    tolerance: TOL,
    extra: { invariants: ['all'], independent: INDEPENDENT, expects_unknown_baseline: ['#sensitive', '#sensitive-ar'] },
  },
  'nested-inline': {
    selectors: ['#p', '#sub', '#sup', '#big'],
    purpose: 'Inline elements with their own baseline (subscript, superscript, larger size): the baseline of each element is that of its own text.',
    provenance: 'the ordering sup < line baseline < sub follows from vertical-align; the other values are Chromium 159 measurements',
    tolerance: TOL,
    extra: { invariants: ['all'], independent: INDEPENDENT, baseline_order: { above: '#sup', line: '#big', below: '#sub' } },
  },
  'clip-paint': {
    selectors: ['#outer', '#clipper', '#in-clipper', '#ar-clipped', '#clipper-pos', '#abs-inside', '#abs-escapes', '#fixed', '#neg', '#block', '#z2', '#z1', '#faded', '#flt'],
    purpose: 'Clipping by the containing-block chain (an absolutely positioned box outside the clipper is not clipped) and CSS 2.1 Appendix E paint order.',
    provenance: 'clip rectangles follow from the CSS (the padding box of #clipper is 150×100 at 20,20); the paint order is the algorithm of CSS 2.1 Appendix E applied by hand: #neg < in-flow < float < inline < positioned z auto/0 (tree order) < z1 < z2',
    tolerance: TOL,
    extra: { invariants: ['all'], independent: INDEPENDENT, paint_order_sequence: ['#neg', '#flt', '#outer', '#block', '#faded', '#z1', '#z2'] },
  },
  'system-font': {
    selectors: ['#sys-ar', '#sys-mixed', '#sys-named'],
    systemFonts: true,
    purpose: 'System fonts and per-character fallback: the faces that really drew the text, files resolved through the platform index or an explicit unknown.',
    provenance: 'machine dependent: the test checks the structure (every face resolved to a file with a hash, or unknown with a reason; segments partition the text), not the names',
    tolerance: TOL,
    extra: { invariants: ['partition', 'structure'], machine_dependent: true },
  },
};
