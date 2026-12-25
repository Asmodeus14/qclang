//! QCLang runtime (placeholder).
//!
//! This crate is reserved for a future runtime library: classical host code
//! that drives compiled QCLang circuits. **It has no functionality yet.**
//! Execution is currently implemented in the compiler crate
//! (`qclang_compiler::execution`: the built-in simulator, Qiskit simulation,
//! noisy IBM device models and real IBM Quantum hardware) and is used through
//! `qclang run --provider ...`.
//!
//! See `docs/runtime/runtime-architecture.md`.

pub use qclang_compiler::VERSION as COMPILER_VERSION;
