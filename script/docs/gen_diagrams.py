#!/usr/bin/env python3
"""Generate the SVG diagrams in docs/assets/ from the *actual* compiler.

    cargo build --release --manifest-path compiler/Cargo.toml
    python script/docs/gen_diagrams.py

Produces:
  compiler-pipeline.svg  the real compilation pipeline (stages that exist)
  ir-lowering.svg        examples/bell.qc -> internal IR -> OpenQASM, from real output
  bell-circuit.svg       circuit drawing parsed from the compiled examples/bell.qasm

The IR and circuit diagrams are built from the compiler's output at generation
time; the script fails if that output no longer has the expected shape, so
the pictures cannot silently drift from the implementation.
"""
import html
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
ASSETS = ROOT / "docs" / "assets"
EXE = ROOT / "compiler" / "target" / "release" / ("qclang.exe" if os.name == "nt" else "qclang")

# Palette: neutral ink + one accent per role.
INK = "#1f2933"
MUTED = "#52606d"
LINE = "#9aa5b1"
PAPER = "#ffffff"
PANEL = "#f5f7fa"
BLUE = "#2f6fdf"      # frontend
TEAL = "#0f8a7e"      # semantic checks
VIOLET = "#6b4fd8"    # IR
AMBER = "#b7791f"     # optional / experimental
SANS = "Segoe UI, Helvetica, Arial, sans-serif"
MONO = "Consolas, 'DejaVu Sans Mono', Menlo, monospace"


def esc(s):
    return html.escape(s, quote=True)


def svg(width, height, body, title):
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
        f'viewBox="0 0 {width} {height}" role="img" aria-label="{esc(title)}">\n'
        f"<title>{esc(title)}</title>\n"
        f'<rect x="0" y="0" width="{width}" height="{height}" rx="10" fill="{PAPER}"/>\n'
        f"{body}</svg>\n"
    )


def text(x, y, s, size=13, fill=INK, weight="normal", anchor="start", family=SANS, style=""):
    st = f' font-style="{style}"' if style else ""
    return (
        f'<text x="{x}" y="{y}" font-family="{family}" font-size="{size}" fill="{fill}" '
        f'font-weight="{weight}" text-anchor="{anchor}"{st}>{esc(s)}</text>\n'
    )


def rect(x, y, w, h, stroke, fill=PAPER, dash=False, rx=8, sw=1.5):
    d = ' stroke-dasharray="6 4"' if dash else ""
    return (
        f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{fill}" '
        f'stroke="{stroke}" stroke-width="{sw}"{d}/>\n'
    )


def arrow(x1, y1, x2, y2, color=LINE, dash=False):
    d = ' stroke-dasharray="5 4"' if dash else ""
    return (
        f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{color}" stroke-width="1.6"{d} '
        f'marker-end="url(#arrow)"/>\n'
    )


DEFS = (
    "<defs>\n"
    f'<marker id="arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" '
    f'orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" fill="{LINE}"/></marker>\n'
    "</defs>\n"
)


def run(*args, cwd=ROOT):
    res = subprocess.run([str(EXE), *args, "--color=never"], cwd=cwd, capture_output=True, text=True)
    if res.returncode != 0:
        sys.exit(f"qclang {' '.join(args)} failed:\n{res.stderr}")
    return res.stdout


# --------------------------------------------------------------------------- A


def pipeline():
    stages = [
        # (title, detail, file, color, dashed)
        ("QCLang source", "a .qc file", "", INK, False),
        ("Lexer", "tokens with line:column; rejects unknown characters", "lexer.rs", BLUE, False),
        ("Parser", "recursive descent → AST", "parser.rs · ast.rs", BLUE, False),
        ("Modules", "reads and links imported files", "modules.rs", BLUE, False),
        ("Semantic analysis", "types, scopes, returns, gate operand types", "semantics/analyzer.rs", TEAL, False),
        ("Affine ownership check", "no cloning · measurement consumes · distinct operands", "semantics/ownership_checker.rs", TEAL, False),
        ("IR builder", "compile-time evaluation · loop unrolling · lowers fn main", "qir/builder.rs", VIOLET, False),
        ("IR verifier", "qubit linearity on concrete qubit ids", "qir/analysis.rs", VIOLET, False),
        ("Promise check", "simulates every function that has given ... expect ...", "promise.rs", TEAL, False),
        ("Optimizer  (only with -O)", "inverse-gate cancellation · dead-qubit elimination · re-verified", "qir/optimizer.rs", AMBER, True),
        ("OpenQASM 3 emitter", "stdgates.inc gates · named registers · statistics", "codegen/", BLUE, False),
        ("OpenQASM 3 program", ".qasm (or .json / IR dump via -f)", "", INK, False),
    ]
    W, box_w, box_h, gap, x0, y0 = 860, 470, 50, 18, 40, 70
    body = DEFS
    body += text(x0, 36, "QCLang compilation pipeline", 20, weight="600")
    body += text(x0, 56, "Every stage exists in compiler/src/. Any stage can stop compilation with diagnostics.", 12.5, MUTED)
    y = y0
    centers = []
    for i, (title, detail, path, color, dashed) in enumerate(stages):
        io = path == ""
        fill = PANEL if io else PAPER
        body += rect(x0, y, box_w, box_h, color, fill=fill, dash=dashed)
        if not io:
            body += f'<rect x="{x0}" y="{y}" width="6" height="{box_h}" rx="3" fill="{color}"/>\n'
        body += text(x0 + 18, y + 21, title, 14, weight="600")
        body += text(x0 + 18, y + 39, detail, 11.5, MUTED)
        if path:
            body += text(x0 + box_w + 16, y + 30, path, 12, MUTED, family=MONO)
        centers.append(y + box_h)
        if i + 1 < len(stages):
            body += arrow(x0 + box_w / 2, y + box_h, x0 + box_w / 2, y + box_h + gap - 2)
        y += box_h + gap

    # Experimental lane
    ly = y + 6
    body += text(x0, ly + 14, "Outside the compile pipeline", 13, AMBER, weight="600")
    lane_h = 66
    body += rect(x0, ly + 24, 380, lane_h, AMBER, dash=True)
    body += text(x0 + 14, ly + 46, "Statevector simulator  (experimental)", 13, weight="600")
    body += text(x0 + 14, ly + 64, "runs verified IR of fn main: qclang run --simulate", 11.5, MUTED)
    body += text(x0 + 14, ly + 80, "simulator.rs · dense 2^n state, sampled measurement", 11.5, MUTED, family=MONO)
    body += rect(x0 + 400, ly + 24, 380, lane_h, LINE, dash=True)
    body += text(x0 + 414, ly + 46, "runtime/ crate  (placeholder)", 13, weight="600")
    body += text(x0 + 414, ly + 64, "no functionality implemented yet", 11.5, MUTED)
    body += text(x0 + 414, ly + 80, "runtime/src/lib.rs", 11.5, MUTED, family=MONO)
    H = ly + 24 + lane_h + 28
    body += text(x0, H - 10, "Not implemented: QIR-Alliance/LLVM QIR · measurement-controlled loops", 11.5, MUTED, style="italic")
    return svg(W, H, body, "QCLang compilation pipeline")


# --------------------------------------------------------------------------- B


def ir_lowering():
    src_path = ROOT / "examples" / "bell.qc"
    tmp = pathlib.Path(tempfile.mkdtemp())
    run("compile", str(src_path), "-f", "both", "-o", str(tmp), "--quiet")
    run("compile", str(src_path), "-f", "qir", "-o", str(tmp), "--quiet")
    qasm = (tmp / "bell.qasm").read_text().splitlines()
    ir = (tmp / "bell.qir.txt").read_text().splitlines()

    src_lines = [l.rstrip() for l in src_path.read_text().splitlines()]
    body_src = [l for l in src_lines if l.strip() and not l.strip().startswith("//") and l.strip() not in ("fn main() -> int {", "}")]
    ir_ops = [l.strip() for l in ir if l.startswith("    ")]
    qasm_ops = [l for l in qasm if l and not l.startswith(("//", "OPENQASM", "include"))]

    # Correspondence groups (source statement -> IR ops -> QASM lines). Checked
    # against the real output so the diagram cannot drift.
    groups = [
        ("qubit a", ["q0 = alloc_qubit |0>"], ["qubit[1] a;"]),
        ("qubit b", ["q1 = alloc_qubit |0>"], ["qubit[1] b;"]),
        ("H(a)", ["apply h q0"], ["h a[0];"]),
        ("CNOT(a, b)", ["apply cnot q0, q1"], ["cx a[0], b[0];"]),
        ("measure(a)", ["c0 = alloc_cbit", "c0 = measure q0"], ["bit[1] ra;", "ra[0] = measure a[0];"]),
        ("measure(b)", ["c1 = alloc_cbit", "c1 = measure q1"], ["bit[1] rb;", "rb[0] = measure b[0];"]),
        ("return 0", ["ret"], []),
    ]
    for key, iops, qops in groups:
        assert any(key in l for l in body_src), (key, body_src)
        for op in iops:
            assert op in ir_ops, (op, ir_ops)
        for op in qops:
            assert op in qasm_ops, (op, qasm_ops)
    assert len(ir_ops) == sum(len(g[1]) for g in groups), ir_ops

    colors = [BLUE, BLUE, VIOLET, VIOLET, TEAL, TEAL, MUTED]
    W = 1000
    col_x = [30, 370, 690]
    col_w = [310, 290, 280]
    row_h = 21
    top = 104
    body = DEFS
    body += text(30, 36, "How examples/bell.qc is lowered", 20, weight="600")
    body += text(30, 56, "Generated from real compiler output: qclang compile examples/bell.qc -f qir  and  -f qasm", 12.5, MUTED)
    heads = [("QCLang source", "examples/bell.qc (fn main)"), ("Internal IR", "qclang compile -f qir"), ("OpenQASM 3", "qclang compile")]
    for (h, sub), x in zip(heads, col_x):
        body += text(x, 84, h, 14, weight="600")
        body += text(x, 99, sub, 11, MUTED, family=MONO)

    def find(lines, needle):
        return next(i for i, l in enumerate(lines) if needle in l)

    # Source and IR columns list lines in order; QASM shows declarations then ops.
    y_src = top + 14
    y_ir = top + 14
    y_q = top + 14
    rows = []
    for (key, iops, qops), color in zip(groups, colors):
        n = max(1, len(iops), len(qops))
        h = n * row_h + 10
        rows.append((key, iops, qops, color, y_src, h))
        y_src += h + 8
    H = y_src + 40
    for key, iops, qops, color, y, h in rows:
        src_line = body_src[find(body_src, key)].split("//")[0].strip()
        for x, w in zip(col_x, col_w):
            body += f'<rect x="{x - 8}" y="{y - 4}" width="{w}" height="{h}" rx="6" fill="{color}" fill-opacity="0.07" stroke="{color}" stroke-opacity="0.5"/>\n'
        body += text(col_x[0], y + 13, src_line, 12.5, family=MONO)
        for k, op in enumerate(iops):
            body += text(col_x[1], y + 13 + k * row_h, op, 12.5, family=MONO)
        if not qops:
            body += text(col_x[2], y + 13, "(no instruction)", 12, MUTED, family=MONO, style="italic")
        for k, op in enumerate(qops):
            body += text(col_x[2], y + 13 + k * row_h, op, 12.5, family=MONO)
        mid = y + h / 2 - 4
        body += arrow(col_x[0] + col_w[0] - 6, mid, col_x[1] - 12, mid, color)
        body += arrow(col_x[1] + col_w[1] - 6, mid, col_x[2] - 12, mid, color)
    body += text(30, H - 16,
                 "Qubits and classical bits get explicit ids (q0, c0) in the IR; in the output, every variable that creates them is a register.",
                 11.5, MUTED)
    return svg(W, H, body, "Lowering of examples/bell.qc to IR and OpenQASM")


# --------------------------------------------------------------------------- C


def circuit():
    src = ROOT / "examples" / "bell.qc"
    tmp = pathlib.Path(tempfile.mkdtemp())
    run("compile", str(src), "-o", str(tmp), "--quiet")
    qasm = (tmp / "bell.qasm").read_text()
    assert qasm == (ROOT / "examples" / "bell.qasm").read_text().replace("\r\n", "\n"), "examples/bell.qasm is stale"

    # The name of each qubit and bit, as it is written in the output.
    qubits, bits = [], []
    ops = []
    for line in qasm.splitlines():
        line = line.strip().rstrip(";")
        if not line or line.startswith(("//", "OPENQASM", "include")):
            continue
        if line.startswith(("qubit[", "bit[")):
            kind, name = line.split("] ")
            wires = qubits if kind.startswith("qubit") else bits
            wires += [f"{name}[{i}]" for i in range(int(kind.split("[")[1]))]
            continue
        if " = measure " in line:
            c, q = line.split(" = measure ")
            ops.append(("measure", [qubits.index(q)], bits.index(c)))
        else:
            name, args = line.split(" ", 1)
            ops.append((name, [qubits.index(a.strip()) for a in args.split(",")], None))
    nq, nc = len(qubits), len(bits)

    # ASAP layering
    level = [0] * nq
    placed = []
    for name, qs, c in ops:
        # A measurement also occupies the classical wire below its qubit, so
        # measurements are drawn in separate columns.
        span = range(min(qs), nq if name == "measure" else max(qs) + 1)
        col = max(level[q] for q in span)
        for q in span:
            level[q] = col + 1
        placed.append((name, qs, c, col))
    ncols = max(level) if level else 0

    x0, dx, y0, dy = 120, 92, 92, 62
    W = x0 + ncols * dx + 70
    yc = y0 + nq * dy
    H = yc + 74
    body = DEFS
    body += text(30, 36, "Bell-state circuit compiled from examples/bell.qc", 18, weight="600")
    body += text(30, 56, "Drawn by parsing the compiler's OpenQASM output (examples/bell.qasm)", 12, MUTED)
    for q in range(nq):
        y = y0 + q * dy
        body += text(30, y + 5, qubits[q], 14, family=MONO)
        body += text(78, y + 5, "|0⟩", 14)
        body += f'<line x1="{x0 - 20}" y1="{y}" x2="{W - 30}" y2="{y}" stroke="{INK}" stroke-width="1.4"/>\n'
    body += text(30, yc + 5, f"{nc} bits", 14, family=MONO)
    for off in (-2, 2):
        body += f'<line x1="{x0 - 20}" y1="{yc + off}" x2="{W - 30}" y2="{yc + off}" stroke="{MUTED}" stroke-width="1.1"/>\n'

    for name, qs, c, col in placed:
        x = x0 + col * dx + dx / 2 - 20
        if name == "cx":
            ctl, tgt = qs
            yc1, yt = y0 + ctl * dy, y0 + tgt * dy
            sign = 1 if yt > yc1 else -1
            # target: circle with a plus drawn on top
            body += f'<circle cx="{x}" cy="{yt}" r="14" fill="{PAPER}" stroke="{BLUE}" stroke-width="2"/>\n'
            body += f'<line x1="{x}" y1="{yc1}" x2="{x}" y2="{yt + sign * 14}" stroke="{BLUE}" stroke-width="2"/>\n'
            body += f'<line x1="{x - 14}" y1="{yt}" x2="{x + 14}" y2="{yt}" stroke="{BLUE}" stroke-width="2"/>\n'
            body += f'<circle cx="{x}" cy="{yc1}" r="6" fill="{BLUE}"/>\n'
        elif name == "measure":
            y = y0 + qs[0] * dy
            body += rect(x - 20, y - 18, 40, 36, TEAL, rx=4, sw=1.8)
            body += f'<path d="M{x - 12},{y + 8} A12,12 0 0 1 {x + 12},{y + 8}" fill="none" stroke="{TEAL}" stroke-width="1.6"/>\n'
            body += f'<line x1="{x}" y1="{y + 8}" x2="{x + 9}" y2="{y - 9}" stroke="{TEAL}" stroke-width="1.6"/>\n'
            for off in (-2, 2):
                body += f'<line x1="{x + off}" y1="{y + 18}" x2="{x + off}" y2="{yc - 8}" stroke="{TEAL}" stroke-width="1.1"/>\n'
            body += f'<path d="M{x - 6},{yc - 10} L{x + 6},{yc - 10} L{x},{yc - 2} z" fill="{TEAL}"/>\n'
            body += text(x, yc + 22, bits[c], 12, TEAL, anchor="middle", family=MONO)
        else:
            y = y0 + qs[0] * dy
            body += rect(x - 20, y - 18, 40, 36, VIOLET, rx=4, sw=1.8)
            body += text(x, y + 6, name.upper(), 16, VIOLET, weight="600", anchor="middle", family=MONO)
    return svg(W, H, body, "Bell-state circuit from examples/bell.qasm")


def main():
    if not EXE.exists():
        sys.exit(f"{EXE} not found; build it with: cargo build --release --manifest-path compiler/Cargo.toml")
    ASSETS.mkdir(parents=True, exist_ok=True)
    for name, fn in [("compiler-pipeline.svg", pipeline), ("ir-lowering.svg", ir_lowering), ("bell-circuit.svg", circuit)]:
        (ASSETS / name).write_text(fn(), encoding="utf-8", newline="\n")
        print("wrote", (ASSETS / name).relative_to(ROOT))


if __name__ == "__main__":
    main()
