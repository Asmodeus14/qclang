//! QCLang runtime (placeholder).
//!
//! This crate is reserved for a future execution runtime: classical host code
//! that drives compiled QCLang circuits on simulators or external providers.
//! **No runtime functionality is implemented yet.** The experimental local
//! statevector simulator lives in the compiler crate
//! (`qclang_compiler::simulator`) and is reachable via `qclang run --simulate`.
//!
//! See `docs/runtime/runtime-architecture.md`.

pub use qclang_compiler::VERSION as COMPILER_VERSION;
