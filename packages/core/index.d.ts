/** A document given as its JSON text (kept byte for byte) or as an object (`JSON.stringify`). */
export type LuteaDocument = string | object;

/** What a tool could not do: an unusable document, a missing font, or a trapped engine. */
export class LuteaError extends Error {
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
  tokens?: LuteaDocument[];
  /** `json`: the lutea.findings/0.2 document. `sarif`: SARIF 2.1.0. */
  format?: 'json' | 'sarif';
  /** Cut the answer to this many bytes, explicitly (a lutea.truncated/0.1 envelope); 0 is none. */
  maxBytes?: number;
}

export interface VerifyOptions {
  /** The element ids the edit was meant to move. */
  targets?: string[];
  /** A list of objectives (center or align-edge), as JSON text or as an array. */
  objectives?: LuteaDocument;
  /** CSS px below which a geometry has not moved (1/64 by default). */
  tolerance?: number;
  maxBytes?: number;
}

export interface PlanOptions {
  maxBytes?: number;
}

export interface MeasureTextOptions {
  /** Axis tag to value, in user space: `{ wght: 700 }`. */
  variations?: Record<string, number>;
}

/**
 * An instance of the core. For the same document texts, every answer is the text the Python
 * binding returns, byte for byte.
 */
export interface Lutea {
  /** The version of the core. */
  readonly version: string;

  /** Register the bytes of a font under the name that intents and requests use for it. */
  addFont(path: string, bytes: Uint8Array | ArrayBuffer): void;

  /** `{format, valid, issues}` for a Lutea document. */
  validate(document: LuteaDocument, options?: AsText): string;
  validate(document: LuteaDocument, options: AsObject): { format: string | null; valid: boolean; issues: string[] };

  /** Check a scene against a contract. Throws {@link LuteaError} for an unusable document. */
  check(scene: LuteaDocument, contract: LuteaDocument, options?: CheckOptions & AsText): string;
  check(scene: LuteaDocument, contract: LuteaDocument, options: CheckOptions & AsObject): Record<string, unknown>;

  /** Compare two scenes of one document (lutea.verify/0.1). */
  verify(before: LuteaDocument, after: LuteaDocument, options?: VerifyOptions & AsText): string;
  verify(before: LuteaDocument, after: LuteaDocument, options: VerifyOptions & AsObject): Record<string, unknown>;

  /**
   * Plan a contract from an intent under a domain profile (lutea.plan/0.1). Give every font the
   * intent names by `file` to {@link Lutea.addFont} first, under that same string.
   */
  plan(intent: LuteaDocument, profile: LuteaDocument, options?: PlanOptions & AsText): string;
  plan(intent: LuteaDocument, profile: LuteaDocument, options: PlanOptions & AsObject): Record<string, unknown>;

  /** Shape a text in a font given to {@link Lutea.addFont}. */
  measureText(font: string, text: string, options?: MeasureTextOptions & AsText): string;
  measureText(font: string, text: string, options: MeasureTextOptions & AsObject): Record<string, unknown>;

  /** Cut a document to a size budget, explicitly. */
  truncate(document: LuteaDocument, maxBytes: number, options?: AsText): string;
  truncate(document: LuteaDocument, maxBytes: number, options: AsObject): Record<string, unknown>;

  /** One line of the conformance-suite protocol in, one line out (no trailing newline). */
  handleLine(line: string): string;
}

/**
 * A new instance of the core. `source` defaults to the `lutea.wasm` beside the module; give bytes,
 * a `WebAssembly.Module` or a `Response` when the file lives elsewhere.
 */
export function createLutea(
  source?: ArrayBuffer | ArrayBufferView | object | Promise<unknown>,
): Promise<Lutea>;
