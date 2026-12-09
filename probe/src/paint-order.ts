// Paint order, by the painting algorithm of CSS 2.1 Appendix E applied to the DOM tree (no hit testing, no pixels).
//
// Within a stacking context, from back to front:
//   1. the context's own box,
//   2. descendants that are stacking contexts or positioned with a negative z-index (by z, then tree order),
//   3. in-flow, non-positioned block-level descendants (their boxes, in tree order),
//   4. non-positioned floats,
//   5. inline-level content of all non-positioned descendants (inline boxes and text, in tree order; inline-blocks,
//      flex items and grid items paint atomically, "as if" they started a stacking context),
//   6. positioned descendants and stacking contexts with z-index auto or 0 (tree order),
//   7. those with a positive z-index (by z, then tree order).
//
// Every element receives a number for its own box (`box`), and an element with text a second one (`text`),
// because the text of a block is painted with inline-level content, after the boxes of all its siblings.
// Simplifications, stated so that nobody trusts more than this: an element that is positioned with z-index auto
// is treated as a complete pseudo stacking context (the spec lets its positioned descendants join the parent
// context); floats and inline-blocks are likewise atomic; `order` of flex items is ignored; the top layer (dialog,
// popover) and `<canvas>` or replaced content internals are not modelled.

export type PaintNode = {
  index: number;
  parent: number;
  display: string;
  position: string;
  zIndex: string;
  float: string;
  parentDisplay: string;
  /** Why the element starts a stacking context, or null. */
  creates: string | null;
  hasText: boolean;
};

export type PaintResult = { box: number[]; text: (number | null)[] };

const ATOMIC_DISPLAY = /^inline-(block|flex|grid|table)$|^-webkit-inline-box$/;
const ITEM_PARENT = /(^|-)(flex|grid)$|^-webkit-(inline-)?box$/;

export function paintOrder(nodes: PaintNode[]): PaintResult {
  const children = new Map<number, number[]>();
  for (const n of nodes) {
    if (n.parent < 0) continue;
    if (!children.has(n.parent)) children.set(n.parent, []);
    children.get(n.parent)!.push(n.index);
  }
  const kids = (i: number) => children.get(i) ?? [];
  const box: number[] = new Array(nodes.length).fill(-1);
  const text: (number | null)[] = new Array(nodes.length).fill(null);
  let counter = 0;

  const zOf = (n: PaintNode): number => {
    const applies = n.position !== 'static' || ITEM_PARENT.test(n.parentDisplay);
    if (!applies || n.zIndex === 'auto') return 0;
    const z = Number.parseInt(n.zIndex, 10);
    return Number.isFinite(z) ? z : 0;
  };
  const classify = (n: PaintNode): 'layer' | 'float' | 'atomic' | 'inline' | 'block' => {
    if (n.creates !== null || n.position !== 'static') return 'layer';
    if (n.float !== 'none') return 'float';
    if (ATOMIC_DISPLAY.test(n.display) || ITEM_PARENT.test(n.parentDisplay)) return 'atomic';
    if (n.display === 'inline') return 'inline';
    return 'block';
  };

  type Item = { t: 'box' | 'text' | 'ctx'; e: number };
  const context = (s: number) => {
    box[s] = counter++;
    const pass1: number[] = [];
    const pass2: number[] = [];
    const pass3: Item[] = [];
    const layers: number[] = [];
    const walk = (e: number) => {
      if (nodes[e].hasText) pass3.push({ t: 'text', e });
      for (const c of kids(e)) {
        const n = nodes[c];
        switch (classify(n)) {
          case 'layer': layers.push(c); break;
          case 'float': pass2.push(c); break;
          case 'atomic': pass3.push({ t: 'ctx', e: c }); break;
          case 'inline': pass3.push({ t: 'box', e: c }); walk(c); break;
          case 'block': pass1.push(c); walk(c); break;
        }
      }
    };
    walk(s);
    const byZ = (a: number, b: number) => zOf(nodes[a]) - zOf(nodes[b]) || a - b;
    for (const l of layers.filter((l) => zOf(nodes[l]) < 0).sort(byZ)) context(l);
    for (const b of pass1) box[b] = counter++;
    for (const f of pass2) context(f);
    for (const it of pass3) {
      if (it.t === 'box') box[it.e] = counter++;
      else if (it.t === 'text') text[it.e] = counter++;
      else context(it.e);
    }
    for (const l of layers.filter((l) => zOf(nodes[l]) === 0)) context(l);
    for (const l of layers.filter((l) => zOf(nodes[l]) > 0).sort(byZ)) context(l);
  };

  const roots = nodes.filter((n) => n.parent < 0).map((n) => n.index);
  for (const r of roots) context(r);
  return { box, text };
}
