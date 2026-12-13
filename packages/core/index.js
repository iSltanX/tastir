// @tastir/core: the Tastir core (wasm32) for JavaScript, in Node and in the browser.
//
// A thin face over the raw memory ABI of `crates/tastir-wasm` (no wasm-bindgen). The engine is
// that of the `tastir` command line; given the same document texts, a tool answers with the text
// the Python binding returns, byte for byte (the command line also records the file paths it was
// given). `asObject: true` parses it. The module reads no file: fonts come through `addFont`.

const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { ignoreBOM: true });

/** What a tool could not do: an unusable document, a missing font, or a trapped engine. */
export class TastirError extends Error {
  constructor(message) {
    super(message);
    this.name = 'TastirError';
  }
}

// `JSON.stringify` turns NaN and Infinity into null, which would silently mean "not given": a
// document that holds one is refused, as Python refuses it, and so is an option.
function finite(key, value) {
  if (typeof value !== 'number' || Number.isFinite(value)) return value;
  throw new TastirError(`the document holds ${value} at \`${key}\`: JSON has no such number`);
}
const textOf = (document) => (typeof document === 'string' ? document : JSON.stringify(document, finite));

function flag(value, name) {
  if (typeof value === 'boolean') return value;
  throw new TastirError(`${name} must be true or false`);
}
function budget(maxBytes) {
  if (Number.isSafeInteger(maxBytes) && maxBytes >= 0) return maxBytes;
  throw new TastirError('maxBytes is a whole number of bytes, 0 for none');
}
function list(value, name) {
  if (Array.isArray(value)) return value;
  throw new TastirError(`${name} is a list`);
}
function tolerancePx(value) {
  if (value === undefined || value === null) return null;
  if (typeof value === 'number' && Number.isFinite(value)) return value;
  throw new TastirError(`tolerance is a finite number of CSS px, not ${String(value)}`);
}

class Tastir {
  #wasm;
  #dead = false;

  constructor(instance) {
    this.#wasm = instance.exports;
    this.version = this.#call({ op: 'version' });
  }

  // Copy `bytes` into the module's memory; the caller gives them back with `dealloc`.
  #put(bytes) {
    const ptr = this.#wasm.alloc(bytes.length) >>> 0;
    new Uint8Array(this.#wasm.memory.buffer, ptr, bytes.length).set(bytes);
    return [ptr, bytes.length];
  }

  // Run `f` and turn a trap (a bug in the engine, or memory exhausted) into a TastirError. A
  // trapped instance may hold a half-written state, so it refuses every later call.
  #guard(f) {
    if (this.#dead) throw new TastirError('this instance trapped earlier: create a new one');
    try {
      return f();
    } catch (e) {
      if (e instanceof WebAssembly.RuntimeError || e instanceof RangeError) {
        this.#dead = true;
        throw new TastirError(`the engine trapped: ${e.message}`);
      }
      throw e;
    }
  }

  #send(exported, line) {
    return this.#guard(() => {
      const [ptr, len] = this.#put(encoder.encode(line));
      const size = this.#wasm[exported](ptr, len) >>> 0;
      this.#wasm.dealloc(ptr, len);
      const at = this.#wasm.out_ptr() >>> 0;
      return decoder.decode(new Uint8Array(this.#wasm.memory.buffer, at, size));
    });
  }

  #call(request, asObject = false) {
    const answer = this.#send('call', JSON.stringify(request));
    if (this.#wasm.failed()) throw new TastirError(answer);
    return asObject ? JSON.parse(answer) : answer;
  }

  /**
   * Register the bytes of a font under the name that intents and requests use for it. `measure`
   * finds a fragment's fonts among them by the SHA-256 of their bytes, whatever their name.
   */
  addFont(path, bytes) {
    const data = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
    this.#guard(() => {
      const [pp, pl] = this.#put(encoder.encode(path));
      const [dp, dl] = this.#put(data);
      this.#wasm.add_font(pp, pl, dp, dl);
      this.#wasm.dealloc(pp, pl);
      this.#wasm.dealloc(dp, dl);
    });
  }

  /** Validate a scene, a contract, findings, an intent, a profile or a plan report. */
  validate(document, { asObject = false } = {}) {
    return this.#call({ op: 'validate', document: textOf(document) }, asObject);
  }

  /** Check a scene against a contract: the findings document, or its SARIF log. */
  check(scene, contract, { tokens = [], format = 'json', maxBytes = 0, asObject = false } = {}) {
    return this.#call({
      op: 'check', scene: textOf(scene), contract: textOf(contract),
      tokens: list(tokens, 'tokens').map(textOf), format, max_bytes: budget(maxBytes),
    }, asObject);
  }

  /** Compare two scenes of one document: changes, objectives and side effects. */
  verify(before, after, { targets = [], objectives, tolerance, maxBytes = 0, asObject = false } = {}) {
    return this.#call({
      op: 'verify', before: textOf(before), after: textOf(after), targets: list(targets, 'targets'),
      objectives: objectives === undefined || objectives === null ? null : textOf(objectives),
      tolerance: tolerancePx(tolerance), max_bytes: budget(maxBytes),
    }, asObject);
  }

  /**
   * Plan a contract from an intent under a domain profile. Give every font the intent names by
   * `file` to `addFont` first, under that same string.
   */
  plan(intent, profile, { maxBytes = 0, asObject = false } = {}) {
    return this.#call({
      op: 'plan', intent: textOf(intent), profile: textOf(profile),
      // An intent given as text keeps its bytes, and the contract records their SHA-256.
      intent_original: typeof intent === 'string', max_bytes: budget(maxBytes),
    }, asObject);
  }

  /**
   * Build the scene of a page from the fragment the probe (`@tastir/probe`) wrote of it. The
   * fragment names each font by the SHA-256 of its bytes: give every one to `addFont` first, under
   * any name (the probe saves web fonts as `<sha256>.<ext>`; a system font is at the fragment's
   * `file.path`). A font not given is an error that names it, unless `allowMissingFonts`, which
   * leaves the ink of its text unknown. The scene is the one `tastir measure` writes.
   */
  measure(fragment, { allowMissingFonts = false, withNotes = false, maxBytes = 0, asObject = false } = {}) {
    const notes = flag(withNotes, 'withNotes');
    const answer = this.#call({
      op: 'measure', fragment: textOf(fragment), allow_missing_fonts: flag(allowMissingFonts, 'allowMissingFonts'),
      notes, max_bytes: budget(maxBytes),
    });
    if (!notes) return asObject ? JSON.parse(answer) : answer;
    const { scene, notes: said } = JSON.parse(answer);
    return { scene: asObject ? JSON.parse(scene) : scene, notes: said };
  }

  /** Shape a text in a font given to `addFont`: glyphs, advance, ink box and control box. */
  measureText(font, text, { variations, asObject = false } = {}) {
    return this.#call({ op: 'measure-text', font, text, variations: variations ?? null }, asObject);
  }

  /**
   * Cut a document to a size budget, explicitly (a tastir.truncated/0.1 envelope). One that fits
   * comes back whole, written anew: indented, with the keys in alphabetical order.
   */
  truncate(document, maxBytes, { asObject = false } = {}) {
    return this.#call({ op: 'truncate', document: textOf(document), max_bytes: budget(maxBytes) }, asObject);
  }

  /** One line of the conformance-suite protocol in, one line out (no trailing newline). */
  handleLine(line) {
    return this.#send('handle', line);
  }
}

async function wasmSource(source) {
  if (source !== undefined) return source;
  const url = new URL('./tastir.wasm', import.meta.url);
  // Node (and runtimes like it) cannot fetch a file: URL; reading it goes through
  // `getBuiltinModule`, so that a browser bundler sees no Node import here.
  if (url.protocol === 'file:' && globalThis.process?.getBuiltinModule) {
    return globalThis.process.getBuiltinModule('node:fs/promises').readFile(url);
  }
  return fetch(url);
}

/**
 * A new instance of the core. `source` defaults to the `tastir.wasm` beside this file; give bytes,
 * a `WebAssembly.Module`, a `Response` or a promise of one when the file lives elsewhere.
 */
export async function createTastir(source) {
  let input = await wasmSource(source);
  if (typeof Response !== 'undefined' && input instanceof Response) {
    if (!input.ok) throw new TastirError(`cannot load tastir.wasm: HTTP ${input.status}`);
    input = await input.arrayBuffer();
  }
  const made = await WebAssembly.instantiate(input, {});
  return new Tastir(made instanceof WebAssembly.Instance ? made : made.instance);
}
