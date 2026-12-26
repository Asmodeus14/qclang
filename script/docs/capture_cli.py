#!/usr/bin/env python3
"""Capture real `qclang` terminal output and render it as SVG "screenshots".

    cargo build --release --manifest-path compiler/Cargo.toml
    python script/docs/capture_cli.py

Each image is produced by running the release binary with `--color=always`,
capturing stdout+stderr byte-for-byte and converting the
ANSI SGR colour codes to SVG. Nothing is retyped or edited. Commands run in a
temporary copy of examples/ so the repository is not modified. Every image is
stamped with the compiler version, commit and platform it was captured from.
"""
import html
import os
import pathlib
import platform
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
ASSETS = ROOT / "docs" / "assets"
EXE = ROOT / "compiler" / "target" / "release" / ("qclang.exe" if os.name == "nt" else "qclang")

CAPTURES = [
    ("cli-help.svg", ["--help"]),
    ("cli-capabilities.svg", ["capabilities"]),
    ("cli-compile.svg", ["compile", "examples/bell.qc", "--show"]),
    ("cli-optimize.svg", ["compile", "examples/optimization.qc", "-O", "--show", "--quiet", "-o", "target/out"]),
    ("cli-semantic-error.svg", ["check", "examples/invalid/type_error.qc"]),
    ("cli-promise-error.svg", ["check", "promise_missing_correction.qc"]),
    ("cli-affine-error.svg", ["compile", "examples/invalid/use_after_measure.qc", "examples/invalid/no_cloning.qc"]),
    ("cli-test.svg", ["test", "examples/invalid"]),
    ("cli-run-local.svg", ["run", "examples/bell.qc", "--provider", "local", "--shots", "1000"]),
]

# Captured only when QCLANG_PYTHON points at a Python with qiskit-ibm-runtime and qiskit-aer.
QISKIT_CAPTURES = [
    ("cli-run-ibm-fake.svg", ["run", "examples/bell.qc", "--provider", "ibm-fake", "--shots", "2000"]),
]

# Terminal palette (dark theme, similar to common defaults).
BG = "#1e2229"
BAR = "#2b313a"
FG = "#d7dde5"
COLORS = {
    30: "#5c6370", 31: "#ef6b73", 32: "#8fd18f", 33: "#e5c07b",
    34: "#6cb6ff", 35: "#c792ea", 36: "#56d4dd", 37: "#d7dde5",
    90: "#7f8794", 91: "#ff8a8a", 92: "#a8e6a8", 93: "#f0d58c",
    94: "#8cc8ff", 95: "#d8a8f5", 96: "#7fe3eb", 97: "#ffffff",
}
FONT = "Consolas, 'DejaVu Sans Mono', Menlo, monospace"
SIZE = 13
CHAR_W = 7.2   # Consolas at 13px
LINE_H = 18
SGR = re.compile(r"\x1b\[([0-9;]*)m")


def parse_ansi(text):
    """Yield lines as lists of (text, style) runs."""
    lines = []
    style = {"fg": None, "bold": False, "dim": False, "underline": False}
    for raw in text.replace("\r\n", "\n").split("\n"):
        runs = []
        pos = 0
        for m in SGR.finditer(raw):
            if m.start() > pos:
                runs.append((raw[pos:m.start()], dict(style)))
            codes = [int(c) for c in m.group(1).split(";") if c] or [0]
            for c in codes:
                if c == 0:
                    style = {"fg": None, "bold": False, "dim": False, "underline": False}
                elif c == 1:
                    style["bold"] = True
                elif c == 2:
                    style["dim"] = True
                elif c == 4:
                    style["underline"] = True
                elif c == 22:
                    style["bold"] = style["dim"] = False
                elif c == 24:
                    style["underline"] = False
                elif c == 39:
                    style["fg"] = None
                elif c in COLORS:
                    style["fg"] = COLORS[c]
            pos = m.end()
        if pos < len(raw):
            runs.append((raw[pos:], dict(style)))
        lines.append(runs)
    while lines and not lines[-1]:
        lines.pop()
    return lines


def render(command, output, stamp):
    """Render one capture; `stamp` is the footer annotation, not program output."""
    lines = [[("$ ", {"fg": "#8fd18f", "bold": True, "dim": False, "underline": False}),
              (command, {"fg": FG, "bold": True, "dim": False, "underline": False})]]
    lines += parse_ansi(output)
    # The footer uses a smaller font (10.5px vs 13px).
    width_chars = max(max(sum(len(t) for t, _ in l) for l in lines), int(len(stamp) * 0.83))
    W = int(max(640, width_chars * CHAR_W + 40))
    top = 44
    H = top + len(lines) * LINE_H + 40
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" role="img" '
        f'aria-label="{html.escape("qclang " + command)}">',
        f"<title>{html.escape(command)}</title>",
        f'<rect width="{W}" height="{H}" rx="10" fill="{BG}"/>',
        f'<path d="M0,10 a10,10 0 0 1 10,-10 h{W - 20} a10,10 0 0 1 10,10 v18 h-{W} z" fill="{BAR}"/>',
        '<circle cx="18" cy="14" r="5" fill="#ff5f57"/><circle cx="36" cy="14" r="5" fill="#febc2e"/>'
        '<circle cx="54" cy="14" r="5" fill="#28c840"/>',
        f'<text x="74" y="18" font-family="{FONT}" font-size="12" fill="#9aa4b2">'
        f"{html.escape(command)}</text>",
    ]
    for i, runs in enumerate(lines):
        y = top + i * LINE_H
        parts = []
        for t, st in runs:
            if not t:
                continue
            attrs = [f'fill="{st["fg"] or FG}"']
            if st["bold"]:
                attrs.append('font-weight="bold"')
            if st["dim"]:
                attrs.append('fill-opacity="0.65"')
            if st["underline"]:
                attrs.append('text-decoration="underline"')
            parts.append(f'<tspan {" ".join(attrs)}>{html.escape(t)}</tspan>')
        if parts:
            out.append(
                f'<text x="16" y="{y}" font-family="{FONT}" font-size="{SIZE}" xml:space="preserve">'
                + "".join(parts) + "</text>"
            )
    out.append(f'<text x="16" y="{H - 14}" font-family="{FONT}" font-size="10.5" fill="#7f8794">'
               f"{html.escape(stamp)}</text>")
    out.append("</svg>")
    return "\n".join(out) + "\n"


def main():
    if not EXE.exists():
        sys.exit(f"{EXE} not found; build it with: cargo build --release --manifest-path compiler/Cargo.toml")
    version = subprocess.run([str(EXE), "--version"], capture_output=True, text=True).stdout.strip()
    commit = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    dirty = subprocess.run(["git", "status", "--porcelain"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    stamp = (f"Captured from {version} (commit {commit}{' + uncommitted changes' if dirty else ''}) "
             f"on {platform.system()} {platform.release()} by script/docs/capture_cli.py")

    work = pathlib.Path(tempfile.mkdtemp())
    shutil.copytree(ROOT / "examples", work / "examples")
    shutil.copy(ROOT / "compiler/tests/ui/fail/promise_missing_correction.qc", work)
    env = dict(os.environ, COLUMNS="100")
    ASSETS.mkdir(parents=True, exist_ok=True)
    captures = list(CAPTURES)
    if os.environ.get("QCLANG_PYTHON"):
        captures += QISKIT_CAPTURES
    else:
        print("QCLANG_PYTHON not set: skipping Qiskit-backed captures")
    for name, args in captures:
        # Merge stderr into stdout at the OS level so lines keep their real order
        # (diagnostics go to stderr, progress and results to stdout).
        res = subprocess.run([str(EXE), "--color=always", *args], cwd=work, env=env,
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        output = res.stdout.decode("utf-8", "replace")
        command = "qclang " + " ".join(args)
        footer = f"exit status {res.returncode} · {stamp}"
        (ASSETS / name).write_text(render(command, output, footer), encoding="utf-8", newline="\n")
        print(f"wrote docs/assets/{name}  (exit {res.returncode})")
    shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
