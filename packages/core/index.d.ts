/**
 * A document given as its JSON text (kept byte for byte) or as an object (`JSON.stringify`). An
 * object that holds NaN or Infinity, which JSON cannot write, throws {@link TastirError}.
 */
export type TastirDocument = string | object;

/** What a tool could not do: an unusable document, a missing font, or a trapped engine. */
export class TastirError extends Error {
  constructor(message: string);
}

export interface AsText {
  asObject?: false;
}
export interface AsObject {
  asObject: true;
}

export interface CheckOptions {
  /** DTCG 2025.10 token documents imported into the contract's tokens first. */
  tokens?: TastirDocument[];
  /** `json`: the tastir.findings/0.2 document. `sarif`: SARIF 2.1.0. */
  format?: 'json' | 'sarif';
  /** Cut the answer to this many bytes, explicitly (a tastir.truncated/0.1 envelope); 0 is none. */
  maxBytes?: number;
}

export interface VerifyOptions {
  /** The element ids the edit was meant to move. */
  targets?: string[];
  /** A list of objectives (center or align-edge), as JSON text or as an array. */
  objectives?: TastirDocument;
  /** CSS px below which a geometry has not moved (1/64 by default). */
  tolerance?: number;
  maxBytes?: number;
}

export interface PlanOptions {
  maxBytes?: number;
}

export interface MeasureOptions {
  /**
   * Measure even when a font the fragment names was not given to {@link Tastir.addFont}: the ink
   * of its text is then unknown (`font-file-unavailable`). By default that is an error naming it.
   */
  allowMissingFonts?: boolean;
  maxBytes?: number;
}

/** A scene with what the conversion could not compute, and why. */
export interface MeasuredWithNotes<S> {
  scene: S;
  notes: string[];
}

export interface MeasureTextOptions {
  /** Axis tag to value, in user space: `{ wght: 700 }`. */
  variations?: Record<string, number>;
}

/**
 * An instance of the core. For the same document texts, every answer is the text the Python
 * binding returns, byte for byte.
 */
export interface Tastir {
  /** The version of the core. */
  readonly version: string;

  /**
   * Register the bytes of a font under the name that intents and requests use for it. `measure`
   * finds a fragment's fonts among them by the SHA-256 of their bytes, whatever their name.
   */
  addFont(path: string, bytes: Uint8Array | ArrayBuffer): void;

  /** `{format, valid, issues}` for a Tastir document. */
  validate(document: TastirDocument, options?: AsText): string;
  validate(document: TastirDocument, options: AsObject): { format: string | null; valid: boolean; issues: string[] };

  /** Check a scene against a contract. Throws {@link TastirError} for an unusable document. */
  check(scene: TastirDocument, contract: TastirDocument, options?: CheckOptions & AsText): string;
  check(scene: TastirDocument, contract: TastirDocument, options: CheckOptions & AsObject): Record<string, unknown>;

  /** Compare two scenes of one document (tastir.verify/0.1). */
  verify(before: TastirDocument, after: TastirDocument, options?: VerifyOptions & AsText): string;
  verify(before: TastirDocument, after: TastirDocument, options: VerifyOptions & AsObject): Record<string, unknown>;

  /**
   * Plan a contract from an intent under a domain profile (tastir.plan/0.1). Give every font the
   * intent names by `file` to {@link Tastir.addFont} first, under that same string.
   */
  plan(intent: TastirDocument, profile: TastirDocument, options?: PlanOptions & AsText): string;
  plan(intent: TastirDocument, profile: TastirDocument, options: PlanOptions & AsObject): Record<string, unknown>;

  /**
   * Build the scene (tastir.scene/0.2) of a page from the fragment (tastir.probe-fragment/0.1)
   * that `@tastir/probe` wrote of it. Give every font the fragment names to
   * {@link Tastir.addFont} first, under any name: they are matched by the SHA-256 of their bytes.
   * The scene is the one `tastir measure` writes.
   */
  measure(fragment: TastirDocument, options?: MeasureOptions & { withNotes?: false } & AsText): string;
  measure(fragment: TastirDocument, options: MeasureOptions & { withNotes?: false } & AsObject): Record<string, unknown>;
  measure(fragment: TastirDocument, options: MeasureOptions & { withNotes: true } & AsText): MeasuredWithNotes<string>;
  measure(fragment: TastirDocument, options: MeasureOptions & { withNotes: true } & AsObject): MeasuredWithNotes<Record<string, unknown>>;
  measure(fragment: TastirDocument, options: MeasureOptions & { withNotes?: boolean; asObject?: boolean }):
    string | Record<string, unknown> | MeasuredWithNotes<string> | MeasuredWithNotes<Record<string, unknown>>;

  /** Shape a text in a font given to {@link Tastir.addFont}. */
  measureText(font: string, text: string, options?: MeasureTextOptions & AsText): string;
  measureText(font: string, text: string, options: MeasureTextOptions & AsObject): Record<string, unknown>;

  /**
   * Cut a document to a size budget, explicitly. One that fits comes back whole, written anew:
   * indented, with the keys in alphabetical order.
   */
  truncate(document: TastirDocument, maxBytes: number, options?: AsText): string;
  truncate(document: TastirDocument, maxBytes: number, options: AsObject): Record<string, unknown>;

  /** One line of the conformance-suite protocol in, one line out (no trailing newline). */
  handleLine(line: string): string;
}

/**
 * A new instance of the core. `source` defaults to the `tastir.wasm` beside the module; give bytes,
 * a `WebAssembly.Module` or a `Response` when the file lives elsewhere.
 */
export function createTastir(
  source?: ArrayBuffer | ArrayBufferView | object | Promise<unknown>,
): Promise<Tastir>;
