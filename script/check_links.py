#!/usr/bin/env python3
"""Check that every relative link and image in the repository's Markdown files
resolves to an existing file (and, for `#anchor` links into Markdown files, an
existing heading). External http(s) links are not fetched.

    python script/check_links.py
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LINK = re.compile(r"!?\[[^\]]*\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)")
HTML_SRC = re.compile(r"""<img[^>]+src=["']([^"']+)["']""")
SKIP_DIRS = {"target", ".git", "node_modules", ".venv"}
# The build of the documentation site makes these. The pages are copies of docs/ whose links only
# work on the site; website/scripts/check-site.mjs checks those.
SKIP_PATHS = [ROOT / "website" / name for name in (".astro", "dist", "src/content/docs")]


def slug(heading):
    s = heading.strip().lower()
    s = re.sub(r"[^\w\- ]", "", s)
    return s.replace(" ", "-")


def anchors(path):
    text = path.read_text(encoding="utf-8")
    text = re.sub(r"```.*?```", "", text, flags=re.S)
    return {slug(m.group(1)) for m in re.finditer(r"^#+\s+(.*)$", text, re.M)}


def main():
    files = [
        p
        for p in ROOT.rglob("*.md")
        if not SKIP_DIRS & set(p.relative_to(ROOT).parts)
        and not any(p.is_relative_to(skipped) for skipped in SKIP_PATHS)
    ]
    errors = 0
    checked = 0
    for md in sorted(files):
        text = md.read_text(encoding="utf-8")
        text_no_code = re.sub(r"```.*?```", "", text, flags=re.S)
        targets = LINK.findall(text_no_code) + HTML_SRC.findall(text_no_code)
        for target in targets:
            if re.match(r"^[a-z]+://", target) or target.startswith("mailto:"):
                continue
            checked += 1
            path_part, _, anchor = target.partition("#")
            dest = md if not path_part else (md.parent / path_part).resolve()
            if not dest.exists():
                errors += 1
                print(f"{md.relative_to(ROOT)}: missing target {target}")
                continue
            if anchor and dest.suffix == ".md" and anchor not in anchors(dest):
                errors += 1
                print(f"{md.relative_to(ROOT)}: missing anchor {target}")
    print(f"{len(files)} Markdown files, {checked} relative links/images checked, {errors} broken")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
