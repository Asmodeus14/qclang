// Runs the compiler and the simulator away from the page, which stays responsive.
import { check_and_compile, initSync, simulate } from "../../wasm/pkg/qclang_wasm.js";
import type { CheckResult, SimulateResult } from "../../wasm/pkg/qclang_wasm.js";

export type ToWorker = { module: WebAssembly.Module } | { source: string };
export type FromWorker =
  | { ready: true }
  | { check: CheckResult }
  | { simulation: SimulateResult }
  | { crash: string };

const reply = (message: FromWorker) => postMessage(message);

addEventListener("message", ({ data }: MessageEvent<ToWorker>) => {
  try {
    if ("module" in data) {
      initSync({ module: data.module });
      reply({ ready: true });
      return;
    }
    // Two messages, so that errors show before a long simulation ends.
    reply({ check: check_and_compile(data.source) });
    reply({ simulation: simulate(data.source) });
  } catch (error) {
    reply({ crash: error instanceof Error ? error.message : String(error) });
  }
});
