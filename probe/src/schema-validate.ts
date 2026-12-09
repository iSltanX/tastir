// A small JSON Schema validator: exactly the keywords probe/fragment.schema.json uses (the probe may depend on
// playwright-core only, so no schema library). Unknown keywords are ignored except where noted.

type Schema = { [k: string]: any };

function typeOf(v: unknown): string {
  if (v === null) return 'null';
  if (Array.isArray(v)) return 'array';
  if (typeof v === 'number') return Number.isInteger(v) ? 'integer' : 'number';
  return typeof v;
}

const typeMatches = (t: string, v: unknown): boolean => {
  const k = typeOf(v);
  return t === k || (t === 'number' && k === 'integer');
};

export function validate(root: Schema, value: unknown): string[] {
  const errors: string[] = [];
  const resolve = (ref: string): Schema => {
    if (!ref.startsWith('#/')) throw new Error(`unsupported $ref ${ref}`);
    let cur: any = root;
    for (const part of ref.slice(2).split('/')) cur = cur[part];
    if (!cur) throw new Error(`unresolved $ref ${ref}`);
    return cur;
  };
  const check = (s: Schema, v: unknown, path: string, out: string[]): void => {
    if (s.$ref) { check(resolve(s.$ref), v, path, out); }
    if (s.const !== undefined && JSON.stringify(s.const) !== JSON.stringify(v)) out.push(`${path}: expected ${JSON.stringify(s.const)}`);
    if (s.enum && !s.enum.some((e: unknown) => JSON.stringify(e) === JSON.stringify(v))) out.push(`${path}: ${JSON.stringify(v)} is not one of ${JSON.stringify(s.enum)}`);
    if (s.type) {
      const types: string[] = Array.isArray(s.type) ? s.type : [s.type];
      if (!types.some((t) => typeMatches(t, v))) { out.push(`${path}: expected ${types.join('|')}, got ${typeOf(v)}`); return; }
    }
    if (typeof v === 'number') {
      if (s.minimum !== undefined && v < s.minimum) out.push(`${path}: ${v} < ${s.minimum}`);
      if (s.exclusiveMinimum !== undefined && v <= s.exclusiveMinimum) out.push(`${path}: ${v} <= ${s.exclusiveMinimum}`);
    }
    if (typeof v === 'string' && s.pattern && !new RegExp(s.pattern).test(v)) out.push(`${path}: does not match ${s.pattern}`);
    if (Array.isArray(v)) {
      if (s.minItems !== undefined && v.length < s.minItems) out.push(`${path}: fewer than ${s.minItems} items`);
      if (s.maxItems !== undefined && v.length > s.maxItems) out.push(`${path}: more than ${s.maxItems} items`);
      if (s.items) v.forEach((x, i) => check(s.items, x, `${path}[${i}]`, out));
    }
    if (v !== null && typeof v === 'object' && !Array.isArray(v)) {
      const o = v as Record<string, unknown>;
      for (const r of s.required ?? []) if (!(r in o)) out.push(`${path}: missing "${r}"`);
      for (const [k, x] of Object.entries(o)) {
        if (s.properties && k in s.properties) check(s.properties[k], x, `${path}.${k}`, out);
        else if (s.additionalProperties === false) out.push(`${path}: unexpected "${k}"`);
        else if (s.additionalProperties && typeof s.additionalProperties === 'object') check(s.additionalProperties, x, `${path}.${k}`, out);
      }
    }
    if (s.oneOf) {
      const results = s.oneOf.map((sub: Schema) => { const e: string[] = []; check(sub, v, path, e); return e; });
      const ok = results.filter((e: string[]) => e.length === 0).length;
      if (ok !== 1) out.push(`${path}: matches ${ok} of the ${s.oneOf.length} alternatives${ok === 0 ? ' (closest: ' + results.reduce((a: string[], b: string[]) => (b.length < a.length ? b : a))[0] + ')' : ''}`);
    }
  };
  check(root, value, '$', errors);
  return errors;
}
