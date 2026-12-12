#!/usr/bin/env python3
"""Build the Rmod GitHub Pages source from the Lmod Sphinx docs.

docs/source/*.rst -> rmod-site/docs/*.md (pandoc + lmod2rmod.lua), and
rmod-site/zensical.toml with the nav taken from docs/source/index.rst.
Then: cd rmod-site && zensical build --clean
"""
import re
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
SRC = HERE.parent / "docs" / "source"
OUT = HERE / "docs"

# Pages about the Lua code of Lmod: keep "Lmod".
KEEP_LMOD = {p.stem for p in SRC.glob("4[45]*.rst")}
SECTION_NAMES = {"Installing Lmod": "Installing Rmod",
                 "Overview and Internal Structure of Lmod": "Lmod internals (the Lua code Rmod is ported from)"}
# Text that says how Lmod is built is wrong for Rmod: (page, old, new).
FIXUPS = [
    ("index", "Rmod is a Lua based module system", "Rmod is a module system, a Rust port of the Lua based Lmod,"),
    ("073_tmod_to_lmod", "Rmod is written in Lua and not TCL. Rmod has to translate TCL into Lua.",
     "Rmod is written in Rust (a port of Lmod, which is written in Lua) and not TCL. "
     "Rmod has to translate TCL into Lua, as Lmod does."),
]
# A note after the page title.
NOTES = {
    "030_installing": "!!! note \"Rmod\"\n    Rmod does not need Lua, luaposix or luafilesystem. Get the `rmod` binary "
                      "and the install steps from [About Rmod](rmod.md). The parts of this page about the "
                      "module command setup, the init files and MODULEPATH are true for Rmod too.\n",
}
HEADING = re.compile(r"^([=\-^~\"'`#*+])\1{2,}\s*$")


def title_of(lines, i):
    """First section title at or after line i."""
    for j in range(i, len(lines) - 1):
        if lines[j].strip() and HEADING.match(lines[j + 1]) and not HEADING.match(lines[j]):
            return lines[j].strip()
    return ""


def scan(paths):
    """label -> (stem, title) and stem -> page title."""
    labels, titles = {}, {}
    for p in paths:
        lines = p.read_text(encoding="utf-8").splitlines()
        titles[p.stem] = title_of(lines, 0)
        for i, ln in enumerate(lines):
            m = re.match(r"^\.\. _([^:]+):\s*$", ln)
            if m:
                labels[m.group(1).lower()] = (p.stem, title_of(lines, i + 1))
    return labels, titles


def fix_roles(text, labels, titles):
    def ref(m):
        txt, tgt = (m.group(1) or "").strip(), (m.group(2) or m.group(3)).strip()
        stem, title = labels.get(tgt.lower(), (None, None))
        if stem is None:
            return txt or tgt
        return f"`{txt or title or tgt} <{stem}.md#{tgt.lower()}>`__"

    def doc(m):
        txt, tgt = (m.group(1) or "").strip(), (m.group(2) or m.group(3)).strip()
        stem = Path(tgt).name
        if stem not in titles:
            return txt or tgt
        return f"`{txt or titles[stem]} <{stem}.md>`__"

    role = r":{}:`(?:([^`<]*)<([^`>]+)>|([^`]+))`"
    text = re.sub(role.format("ref"), ref, text)
    text = re.sub(role.format("doc"), doc, text)
    # mermaid directive -> code block that the mermaid fence renders
    return re.sub(r"^\.\. mermaid::\s*\n((?:[ \t]+:[^\n]*\n)*)", ".. code-block:: mermaid\n", text, flags=re.M)


def pandoc(rst_text, keep):
    cmd = ["pandoc", "-f", "rst", "-t", "gfm", "--wrap=none",
           "--lua-filter", str(HERE / "lmod2rmod.lua"), "-M", f"keep_lmod={'true' if keep else 'false'}"]
    return subprocess.run(cmd, input=rst_text, capture_output=True, text=True, check=True).stdout


def toctrees(index_text):
    """[(section title, [stems])] in index.rst order."""
    out, section = [], None
    lines = index_text.splitlines()
    i = 0
    while i < len(lines):
        if i + 1 < len(lines) and lines[i].strip() and HEADING.match(lines[i + 1]):
            section = lines[i].strip()
        if lines[i].startswith(".. toctree::"):
            stems = []
            i += 1
            while i < len(lines) and (not lines[i].strip() or lines[i].startswith(" ")):
                s = lines[i].strip()
                if s and not s.startswith(":"):
                    stems.append(s)
                i += 1
            out.append((section, stems))
            continue
        i += 1
    return out


def index_overview(index_text, labels, titles):
    """The PURPOSE and OVERVIEW parts of index.rst, as Rmod text."""
    m = re.search(r"^PURPOSE\n.*?(?=^Lmod Web Sites\n)", index_text, flags=re.S | re.M)
    if not m:
        return ""
    md = pandoc(fix_roles(m.group(0), labels, titles), keep=False)
    md = re.sub(r"^# (\w+)$", lambda h: "## " + h.group(1).title(), md, flags=re.M)
    return fixup("index", md)


def fixup(stem, md):
    for page, old, new in FIXUPS:
        if page == stem:
            if old not in md:
                print(f"warning: fixup text not found in {stem}: {old[:40]}", file=sys.stderr)
            md = md.replace(old, new)
    if stem in NOTES:
        head, _, rest = md.partition("\n")
        md = f"{head}\n\n{NOTES[stem]}{rest}"
    return md


def toml_str(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def main():
    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.mkdir(parents=True)
    pages = sorted(SRC.glob("*.rst"))
    labels, titles = scan(pages)
    index_text = (SRC / "index.rst").read_text(encoding="utf-8")
    sections = toctrees(index_text)

    nav = ['  { "Home" = "index.md" },', '  { "About Rmod" = "rmod.md" },']
    for section, stems in sections:
        name = SECTION_NAMES.get(section, section)
        items = []
        for stem in stems:
            p = SRC / f"{stem}.rst"
            if not p.exists():
                print(f"missing {p}", file=sys.stderr)
                continue
            keep = stem in KEEP_LMOD
            md = pandoc(fix_roles(p.read_text(encoding="utf-8"), labels, titles), keep)
            (OUT / f"{stem}.md").write_text(fixup(stem, md), encoding="utf-8")
            title = titles[stem] if keep else re.sub(r"\bLmod\b", "Rmod", titles[stem])
            items.append(f'{{ {toml_str(title)} = "{stem}.md" }}')
        nav.append(f"  {{ {toml_str(name)} = [ {', '.join(items)} ] }},")

    home = (HERE / "home.md").read_text(encoding="utf-8")
    (OUT / "index.md").write_text(home.replace("@OVERVIEW@", index_overview(index_text, labels, titles)), encoding="utf-8")
    readme = (HERE.parent / "README.md").read_text(encoding="utf-8")
    readme = readme.split("\n## License", 1)[0].replace("# Rmod\n", "# About Rmod\n", 1)
    readme = readme.replace('src="rmod-site/assets/', 'src="assets/').replace('href="License"', 'href="https://github.com/dirkpetersen/Rmod/blob/Rmod/License"')
    (OUT / "rmod.md").write_text(readme, encoding="utf-8")
    shutil.copytree(SRC / "_static", OUT / "_static")
    shutil.copytree(HERE / "assets", OUT / "assets")

    # pandoc drops a label that sits on a page title: link to the page then
    # Markdown headings (README.md) get an id from their text, too.
    # shortcut: simple slug (no punctuation, spaces to "-"); fine for plain ASCII headings.
    slug = lambda h: re.sub(r"[^\w\- ]", "", h).strip().lower().replace(" ", "-")
    ids = {p.name: set(re.findall(r'id="([^"]+)"', t)) | {slug(h) for h in re.findall(r"^#+ (.+)$", t, re.M)}
           for p in OUT.glob("*.md") for t in [p.read_text(encoding="utf-8")]}
    for p in OUT.glob("*.md"):
        text = p.read_text(encoding="utf-8")
        fixed = re.sub(r"\]\(([\w.-]+\.md)#([^)\s]+)\)",
                       lambda m: m.group(0) if m.group(2) in ids.get(m.group(1), ()) else f"]({m.group(1)})", text)
        if fixed != text:
            p.write_text(fixed, encoding="utf-8")

    cfg = (HERE / "zensical.base.toml").read_text(encoding="utf-8")
    (HERE / "zensical.toml").write_text(cfg.replace("@NAV@", "\n".join(nav)), encoding="utf-8")
    print(f"wrote {len(list(OUT.glob('*.md')))} pages to {OUT}")


if __name__ == "__main__":
    main()
