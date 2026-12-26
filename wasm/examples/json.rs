//! What the bindings return, computed natively. `parity.mjs` compares it with WebAssembly.
//!
//! Reads one path per line, and prints one line of JSON for each.
use std::io::BufRead;

fn main() {
    for path in std::io::stdin().lock().lines() {
        let path = path.expect("a line of text");
        let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let both = [qclang_wasm::check(&source), qclang_wasm::run(&source)];
        println!("{}", serde_json::json!(both));
    }
}
