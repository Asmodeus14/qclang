// Starts the worker, and starts a new one after a crash or a stop: a WebAssembly module that has
// crashed cannot be used again, and one that is computing cannot be interrupted.
import wasm from "../../wasm/pkg/qclang_wasm_bg.wasm?url";
import type { CheckResult, SimulateResult } from "../../wasm/pkg/qclang_wasm.js";
import type { FromWorker, ToWorker } from "./worker";

export type End =
  | { kind: "done" }
  | { kind: "stopped" }
  /** The worker has been replaced, so the next run works. */
  | { kind: "crashed"; message: string }
  /** The compiler could not be loaded. The next run tries again. */
  | { kind: "missing"; message: string };

export interface Listener {
  check(result: CheckResult): void;
  simulation(result: SimulateResult): void;
  end(end: End): void;
}

async function load(): Promise<WebAssembly.Module> {
  const response = await fetch(wasm);
  if (!response.ok) throw new Error(`the server answered ${response.status}`);
  return WebAssembly.compile(await response.arrayBuffer());
}

export class Compiler {
  #module: Promise<WebAssembly.Module> | null = null;
  #worker: Worker | null = null;
  #ready = false;
  #listener: Listener | null = null;

  constructor() {
    // A failure is reported by `run`.
    this.#start().catch(() => {});
  }

  /** Check, compile and simulate `source`. A run that is still going is stopped. */
  async run(source: string, listener: Listener): Promise<void> {
    this.stop();
    this.#listener = listener;
    try {
      const worker = await this.#start();
      // Another run or a stop may have come in while the compiler was loading.
      if (this.#listener === listener) this.#send(worker, { source });
    } catch (error) {
      if (this.#listener !== listener) return;
      this.#finish({ kind: "missing", message: error instanceof Error ? error.message : String(error) });
    }
  }

  stop(): void {
    if (!this.#listener) return;
    this.#replace();
    this.#finish({ kind: "stopped" });
  }

  async #start(): Promise<Worker> {
    this.#module ??= load();
    let module;
    try {
      module = await this.#module;
    } catch (error) {
      this.#module = null;
      throw error;
    }
    if (!this.#worker) {
      const worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
      this.#worker = worker;
      this.#ready = false;
      worker.addEventListener("message", ({ data }: MessageEvent<FromWorker>) => {
        if (worker === this.#worker) this.#receive(data);
      });
      worker.addEventListener("error", (event) => {
        event.preventDefault();
        if (worker === this.#worker) this.#receive({ crash: event.message || "the worker failed" });
      });
      this.#send(worker, { module });
    }
    return this.#worker;
  }

  #send(worker: Worker, message: ToWorker): void {
    worker.postMessage(message);
  }

  #receive(message: FromWorker): void {
    if ("ready" in message) {
      this.#ready = true;
    } else if ("crash" in message) {
      const kind = this.#ready ? "crashed" : "missing";
      // One that cannot even start would fail again and again, so the next run starts it.
      if (this.#ready) this.#replace();
      else this.#drop();
      this.#finish({ kind, message: message.crash });
    } else if ("check" in message) {
      this.#listener?.check(message.check);
    } else {
      this.#listener?.simulation(message.simulation);
      this.#finish({ kind: "done" });
    }
  }

  #drop(): void {
    this.#worker?.terminate();
    this.#worker = null;
  }

  #replace(): void {
    this.#drop();
    // Ready before the next run. A failure is reported by `run`.
    this.#start().catch(() => {});
  }

  #finish(end: End): void {
    const listener = this.#listener;
    this.#listener = null;
    listener?.end(end);
  }
}
