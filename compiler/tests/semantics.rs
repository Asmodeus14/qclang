//! Type checking and scope rules (SemanticAnalyzer).
mod common;
use common::{err, main_with, ok};

#[test]
fn boolean_literals_type_check() {
    ok(&main_with("let b: bool = true; let c: bool = !false;"));
}

#[test]
fn type_mismatch_in_let() {
    err(&main_with("let b: bool = 1;"), "Type mismatch");
    err(&main_with("let s: string = 1.5;"), "Type mismatch");
}

#[test]
fn int_widens_to_float_but_not_back() {
    ok(&main_with("let f: float = 1;"));
    err(&main_with("let i: int = 1.5;"), "Type mismatch");
}

#[test]
fn cbit_accepts_int_and_compares_with_int() {
    // Regression: `cbit c;` (default 0) and `m == 1` used to be type errors.
    ok(&main_with(
        "cbit c; qubit q = |0>; let m: cbit = measure(q); let same: bool = m == 1;",
    ));
}

#[test]
fn qubits_cannot_be_compared() {
    err(
        &main_with("qubit a = |0>; qubit b = |0>; let x: bool = a == b;"),
        "cannot be compared",
    );
}

#[test]
fn undefined_variable() {
    err(&main_with("let x: int = y;"), "Variable 'y' not found");
}

#[test]
fn duplicate_variable_reported_once() {
    let errors = err(
        &main_with("let x: int = 1; let x: int = 2;"),
        "already defined",
    );
    assert_eq!(errors.len(), 1, "{:?}", errors);
}

#[test]
fn shadowing_in_inner_scope_is_allowed() {
    ok(&main_with("let x: int = 1; { let x: int = 2; }"));
}

#[test]
fn block_scoped_variables_do_not_leak() {
    err(
        &main_with("{ let inner: int = 1; } let y: int = inner;"),
        "not found",
    );
}

#[test]
fn immutable_assignment_rejected() {
    err(&main_with("let x: int = 1; x = 2;"), "immutable");
    ok(&main_with("let mut x: int = 1; x = 2; x += 3;"));
}

#[test]
fn index_assignment_respects_mutability() {
    // Regression: `c[0] = ...` used to bypass the mutability check.
    err(
        &main_with("cbit c[2]; qubit q = |0>; c[0] = measure(q);"),
        "immutable",
    );
    ok(&main_with(
        "mut cbit c[2]; qubit q = |0>; c[0] = measure(q);",
    ));
}

#[test]
fn quantum_values_cannot_be_reassigned() {
    err(
        &main_with("qubit q = |0>; q = |1>;"),
        "Cannot reassign quantum value",
    );
    err(
        &main_with("qreg q[2] = |00>; q[0] = |1>;"),
        "Cannot reassign quantum value",
    );
}

#[test]
fn quantum_values_cannot_be_mutable() {
    err(&main_with("let mut q: qubit = |0>;"), "cannot be mutable");
}

#[test]
fn single_qubit_needs_one_bit_ket() {
    err(
        &main_with("qubit q = |10>;"),
        "must be initialized with |0> or |1>",
    );
}

#[test]
fn qreg_size_must_match_ket() {
    err(&main_with("qreg q[3] = |01>;"), "doesn't match qreg size");
}

#[test]
fn gate_operands_must_be_qubits() {
    // Regression: `H(5)` used to be accepted and emit nothing.
    err(&main_with("H(5);"), "expects qubit operands");
    err(
        &main_with("let n: int = 1; X(n);"),
        "expects qubit operands",
    );
}

#[test]
fn gate_arity_is_checked() {
    err(
        &main_with("qubit a = |0>; CNOT(a);"),
        "expects 2 qubit arguments, got",
    );
    err(
        &main_with("qubit a = |0>; qubit b = |0>; H(a, b);"),
        "expects 1 qubit argument, got",
    );
}

#[test]
fn rotation_angle_must_be_numeric() {
    err(
        &main_with("qubit q = |0>; RX(true, q);"),
        "must be a number",
    );
    ok(&main_with("qubit q = |0>; RX(1, q); RY(0.5, q);"));
}

#[test]
fn whole_register_only_for_single_qubit_gates() {
    ok(&main_with("qreg q[2] = |00>; H(q);"));
    err(
        &main_with("qreg q[2] = |00>; qreg r[2] = |00>; CNOT(q, r);"),
        "whole register",
    );
}

#[test]
fn measure_requires_a_single_qubit() {
    err(
        &main_with("qreg q[2] = |00>; let r: cbit = measure(q);"),
        "measure() takes a single qubit",
    );
    err(
        &main_with("let n: int = 0; let r: cbit = measure(n);"),
        "Cannot measure",
    );
}

#[test]
fn constant_index_out_of_bounds() {
    err(&main_with("qreg q[2] = |00>; H(q[2]);"), "out of bounds");
}

#[test]
fn conditions_must_be_bool() {
    // Regression: conditions were never type-checked.
    err(
        &main_with("let x: int = 1; if (x) { }"),
        "condition must be bool",
    );
    err(&main_with("while (1) { }"), "condition must be bool");
}

#[test]
fn range_bounds_must_be_int() {
    err(
        &main_with("for i in range(0, 2.5) { }"),
        "range() bounds must be int",
    );
}

#[test]
fn break_outside_loop() {
    err(&main_with("break;"), "outside loop");
}

#[test]
fn functions_may_be_called_before_definition() {
    // Regression: "Function 'later' used before definition".
    ok("fn main() -> int { let x: int = later(); return x; } fn later() -> int { return 1; }");
}

#[test]
fn recursion_is_an_error() {
    let main = "fn main() -> int { return 0; }";
    // Directly, even when a base case would end it.
    err(
        &format!(
            "fn f(n: int) -> int {{\n if (n == 0) {{ return 0; }}\n return f(n - 1);\n}} {main}"
        ),
        "at line 3:9: Function 'f' is recursive: f -> f",
    );
    // Through other functions: the line is the call that closes the circle.
    err(
        &format!("fn f() -> int {{ return g(); }}\nfn g() -> int {{ return k(); }}\nfn k() -> int {{ return f(); }}\n{main}"),
        "at line 3:24: Function 'f' is recursive: f -> g -> k -> f",
    );
    err(
        "fn main() -> int { return main(); }",
        "Function 'main' is recursive: main -> main",
    );
    // Separate circles are all reported; `d` only calls into them.
    let errors = err(
        &format!("fn a() -> int {{ return a(); }} fn b() -> int {{ return c(); }} fn c() -> int {{ return b(); }} fn d() -> int {{ return a() + b(); }} {main}"),
        "a -> a",
    );
    assert_eq!(errors.len(), 2, "{:?}", errors);
    assert!(errors[1].contains("b -> c -> b"), "{:?}", errors);
}

#[test]
fn functions_cannot_take_the_name_of_a_gate() {
    // Regression: `h(a)` meant the gate, and the function was ignored.
    for name in ["h", "Swap", "measure"] {
        err(
            &format!(
                "fn {name}(q: qubit) -> () {{ X(q); return; }} fn main() -> int {{ return 0; }}"
            ),
            "has the name of a built-in operation",
        );
    }
}

#[test]
fn calling_a_function_in_several_places_is_not_recursion() {
    ok("fn a() -> int { return 1; } fn b() -> int { return a() + a(); } fn c() -> int { return a() + b(); }
        fn main() -> int { return a() + b() + c(); }");
}

#[test]
fn call_arguments_are_type_checked() {
    err(
        "fn f(x: int) -> int { return x; } fn main() -> int { let y: int = f(true); return 0; }",
        "expects int, got bool",
    );
    err(
        "fn f(x: int) -> int { return x; } fn main() -> int { let y: int = f(); return 0; }",
        "expects 1 arguments, got 0",
    );
}

#[test]
fn return_type_checked() {
    err("fn main() -> int { return true; }", "Return type mismatch");
    err(
        "fn f() -> () { return 1; } fn main() -> int { return 0; }",
        "Cannot return a value",
    );
}

#[test]
fn missing_return_is_an_error() {
    err(
        "fn main() -> int { let x: int = 1; }",
        "must return a value",
    );
    // all paths return
    ok("fn main() -> int { let b: bool = true; if (b) { return 1; } else { return 0; } }");
}

#[test]
fn no_spurious_return_warning() {
    // Regression: every non-unit function used to produce a warning.
    let res =
        qclang_compiler::Compiler::compile_with_stats("fn main() -> int { return 0; }", false)
            .unwrap();
    assert!(res.warnings.is_empty(), "{:?}", res.warnings);
}

#[test]
fn structs_and_tuples() {
    ok("struct P { x: int, y: float, }; fn main() -> int { let p: P = P { x: 1, y: 2.0 }; let a: int = p.x; let t: (int, bool) = (1, true); let b: bool = t.1; return 0; }");
    err(
        "struct P { x: int, }; fn main() -> int { let p: P = P { }; return 0; }",
        "Missing field 'x'",
    );
    err(
        "struct P { x: int, }; fn main() -> int { let p: P = P { x: true }; return 0; }",
        "expects int, got bool",
    );
    err("struct P { x: int, }; fn main() -> int { let p: P = P { x: 1 }; let z: int = p.z; return 0; }", "no field 'z'");
}

#[test]
fn type_alias_resolves() {
    ok("type Count = int; fn main() -> int { let c: Count = 3; return c; }");
    err(
        "type Bad = Nope; fn main() -> int { return 0; }",
        "Unknown type",
    );
}
