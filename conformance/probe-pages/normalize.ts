// What a saved expectation may say about faces. A web font is the same on every machine, so its PostScript name
// and glyph count are recorded; a system font is whatever the operating system provides (STIX Two Math on macOS,
// something else elsewhere), so every system face is recorded as `<system>` and its glyph count is not recorded.

type Json = any;

export function faceLabel(fragment: Json, id: unknown): unknown {
  if (typeof id !== 'string') return id;
  const f = fragment.fonts.find((x: Json) => x.id === id);
  return f.custom ? f.postscript_name : '<system>';
}

export function normalizedFaces(fragment: Json, faces: Json): Json {
  if (!Array.isArray(faces)) return faces;
  const out: { postscript_name: unknown; glyph_count: number | null }[] = [];
  for (const x of faces) {
    const label = faceLabel(fragment, x.font);
    const system = label === '<system>';
    const seen = out.find((o) => o.postscript_name === label);
    if (seen && system) continue;
    out.push({ postscript_name: label, glyph_count: system ? null : x.glyph_count });
  }
  return out;
}

export function normalizedSegments(fragment: Json, segments: Json): Json {
  if (!Array.isArray(segments)) return segments;
  const out: { range: [number, number]; font: unknown }[] = [];
  for (const s of segments) {
    const font = faceLabel(fragment, s.font);
    const last = out[out.length - 1];
    if (last && JSON.stringify(last.font) === JSON.stringify(font) && last.range[1] === s.range.start) last.range[1] = s.range.end;
    else out.push({ range: [s.range.start, s.range.end], font });
  }
  return out;
}
