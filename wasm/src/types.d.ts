/** A place in the source. All fields are null for an error that belongs to no place. */
export interface Place {
  /** `main.qc` is the program. A place can also be in the library, such as `std/states.qc`. */
  file: string | null;
  /** Lines and columns count from 1, in characters, as in the printed text. */
  line: number | null;
  col: number | null;
  /** In characters, at least 1. */
  length: number | null;
  /** From the start of the file in UTF-16 units, for `slice` and editors. Can be equal to `end`. */
  start: number | null;
  end: number | null;
}

export interface Diagnostic extends Place {
  severity: "error" | "warning";
  kind: "syntax" | "import" | "semantic" | "ownership" | "circuit" | "promise" | "internal";
  message: string;
  /** For promises: the input, and what should and what does come out. */
  given: string | null;
  expected: string | null;
  actual: string | null;
  /** The measurement results for which the promise fails, if it does not always fail. */
  when: string | null;
  hint: string | null;
  /** Other places that matter, such as the measurement that consumed a qubit. */
  related: (Place & { label: string })[];
  /** Everything as the command line prints it, without colours. */
  text: string;
}

export interface PromiseResult extends Place {
  function: string;
  /** `skipped`: too large to simulate. `invalid`: it could not be checked because of an error. */
  status: "kept" | "broken" | "skipped" | "invalid";
  /** The first line of the promise. */
  text: string;
}

export interface CheckResult {
  ok: boolean;
  /** OpenQASM 3, or null if there is an error. */
  qasm: string | null;
  promises_kept: number;
  promises_skipped: number;
  /** Every promise in source order. Empty if an error stops the check before the promises. */
  promises: PromiseResult[];
  /** Errors, or warnings if `ok`. */
  diagnostics: Diagnostic[];
}

export interface Amplitude {
  /** One digit for each of the branch's `qubits`, from left to right. */
  digits: string;
  re: number;
  im: number;
  probability: number;
}

/** One way in which the measurements can turn out. */
export interface Branch {
  bits: string;
  probability: number;
  /** The qubits that were not measured, by their names in the source. */
  qubits: string[];
  /** Their state, without amplitudes that are 0: at most 256, the most likely ones. */
  state: Amplitude[];
  amplitude_count: number;
}

export type SimulateResult =
  | {
      ok: true;
      bit_count: number;
      /**
       * How likely each measurement result is, ordered by `bits`: at most 256, the most likely ones.
       * The first digit is the first bit of the program, as in `expect`. Qiskit prints it last.
       */
      outcomes: { bits: string; probability: number }[];
      outcome_count: number;
      /** At most 64, the most likely ones. */
      branches: Branch[];
      branch_count: number;
    }
  | { ok: false; diagnostics: Diagnostic[] };
