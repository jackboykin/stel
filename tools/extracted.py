"""What the extractors share: the names the tree asks of a generated module,
found in the code that uses them, and the door each is run through.

A name is said once, where it is used. So a module holds what is asked of it
and nothing else, and a name no upstream has is the compiler's to refuse.
"""

import argparse
import functools
import json
import pathlib
import re
import subprocess
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
# The register a field is of.
OF = re.compile(r"\bRegField::extracted\((\w+)")
MODEL = 'any(test, feature = "mock")'
# A comment or a string, neither of which uses a name, or a quote mark's own literal.
NOT_CODE = re.compile(r"//[^\n]*|/\*.*?\*/|'\\?\"'|\"(?:\\.|[^\"\\])*\"", re.S)


@functools.cache
def sources():
    """Every Rust file's code by its path, comments and strings blanked."""
    listed = subprocess.run(
        ["git", "ls-files", "-co", "--exclude-standard", "*.rs"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=True,
    ).stdout.split()
    return {f: NOT_CODE.sub(" ", (ROOT / f).read_text()) for f in listed if (ROOT / f).exists()}


def block(text, at):
    """Where the braces opened first after `at` close."""
    depth = 0
    for m in re.compile(r"[{}]").finditer(text, at):
        depth += 1 if m[0] == "{" else -1
        if depth == 0:
            return m.end()
    raise SystemExit("braces that never close")


@functools.cache
def parts():
    """The tree's code as (file, the condition it is compiled under, code):
    a module declared under a `cfg` is apart from the file that holds it."""
    under = {}
    found = []
    # The conditions' quotes went with the strings.
    gate = re.compile(
        r"#\[cfg\((test|any\(test, feature =  *\))\)\]\s*(?:pub(?:\(crate\))? )?mod (\w+)\s*([;{])"
    )
    for file, text in sources().items():
        kept, last = "", 0
        for m in gate.finditer(text):
            if m.start() < last:
                continue
            when = "test" if m[1] == "test" else MODEL
            if m[3] == ";":
                home = pathlib.PurePath(file)
                home = home.parent if home.stem in ("mod", "lib", "main") else home.with_suffix("")
                under[str(home / m[2])] = when
                continue
            kept += text[last : m.start()]
            last = block(text, m.end() - 1)
            found.append((file, when, text[m.end() : last]))
        found.append((file, None, kept + text[last:]))
    return [
        (
            f,
            when
            or next((w for d, w in under.items() if f == f"{d}.rs" or f.startswith(d + "/")), None),
            t,
        )
        for f, when, t in found
    ]


def leaves(tree, path=()):
    """Each path a `use` tree names, braces opened: `a::{b, c as d}` is
    (a, b) and (a, c as d)."""
    head, brace, rest = tree.partition("{")
    path += tuple(p.strip() for p in head.split("::") if p.strip())
    if not brace:
        yield path
        return
    depth, item = 0, ""
    for c in rest:
        if c in ",}" and depth == 0:
            if item.strip():
                yield from leaves(item, path)
            item = ""
            if c == "}":
                return
            continue
        depth += (c == "{") - (c == "}")
        item += c


@functools.cache
def uses(file):
    """The module paths a file's `use`s bind to a name of its own."""
    return [leaf for m in re.finditer(r"\buse ([^;]+);", sources()[file]) for leaf in leaves(m[1])]


def called(file, module):
    """The names `module` goes by in a file: its own, one a `use` gives it,
    and one the file above gave it and this one takes from there."""
    names = {module}
    for *path, last in uses(file):
        last, _, alias = last.partition(" as ")
        if last == module or (last == "self" and path[-1:] == [module]):
            names.add(alias.strip() or module)
        elif path == ["super"]:
            home = file.rpartition("/")[0]
            above = {f"{home}.rs", f"{home}/mod.rs"} & sources().keys() - {file}
            if any(last in called(f, module) for f in above):
                names.add(alias.strip() or last)
    return names


def asked(output):
    """Each name the tree asks of the module `output`, and the condition all
    its askers are compiled under, or None."""
    module = pathlib.PurePath(output).stem
    names = {}
    for file, when, text in parts():
        if file == output:
            continue
        taken = set(re.findall(rf"\b(?:{'|'.join(called(file, module))})\s*::\s*(\w+)", text))
        # A macro given the module names what it asks for by the argument.
        for macro in re.finditer(r"\bmacro_rules! (\w+)", text):
            given = re.findall(rf"\b{macro[1]}!\(([^;]*?)\)", text)
            if set(re.findall(r"\w+", " ".join(given))) & called(file, module):
                rules = text[macro.start() : block(text, macro.start())]
                taken.update(re.findall(r"\$\w+::(\w+)", rules))
        for *path, last in uses(file):
            if path[-1:] != [module]:
                continue
            last = last.split(" as ")[0]
            if last == "*":
                taken.update(re.findall(r"\b[A-Z]\w+", text))
            elif re.search(rf"\b{last}\b", text):
                taken.add(last)
        for name in taken:
            names.setdefault(name, set()).add(when)
    return {n: None if None in w else MODEL if MODEL in w else "test" for n, w in names.items()}


def written(output, facts):
    """The constants the tree asks of `output`, out of each name's type and
    value, and those another of them names."""
    names = asked(output).keys() & facts.keys()
    names |= {r for n in names for r in OF.findall(facts[n][1]) if r in facts}
    return [f"pub const {n}: {ty} = {v};" for n, (ty, v) in facts.items() if n in names]


def gated(output, content):
    """A module not exported, each item that only tests or the model ask for
    under their condition, unless all of it is."""
    names = asked(output)
    whole = next((when for f, when, _ in parts() if f == output), None)

    # A register is needed wherever a field of it is.
    for field, reg in re.findall(rf"^pub const (\w+): .*{OF.pattern}", content, re.M):
        if reg not in names or names[field] != names[reg]:
            names[reg] = names[field] and names.get(reg, names[field]) and MODEL

    def gate(m):
        when = names.get(m[2])
        return f"#[cfg({when})]\n{m[0]}" if when not in (None, whole) else m[0]

    content = re.sub(r"^pub (const|fn) (\w+)", gate, content, flags=re.M)
    return re.sub(r"^pub ", "pub(crate) ", content, flags=re.M)


def exported(output):
    """Whether the module is `pub` where its crate declares it, or all it holds is."""
    module = pathlib.PurePath(output).stem
    crate = output.split("src/")[0] + "src/"
    return any(
        re.search(rf"\bpub (?:mod {module}|use {module}::\*);", t)
        for f, t in sources().items()
        if f.startswith(crate)
    )


def reached(output, lines):
    """The `use`s that bring the register types and the hardware ids from the
    core's root to a table as deep as `output`."""
    said = "\n".join(lines)
    uses = []
    for module, names in (
        ("discovery_defs", re.findall(r"\w+_HWID\b", said)),
        ("reg", re.findall(r"\b(\w+)::extracted\(", said)),
    ):
        names = sorted(set(names))
        if names and module != pathlib.PurePath(output).stem:
            up = "super::" * len(pathlib.PurePath(output).relative_to("core/src").parts)
            these = names[0] if len(names) == 1 else "{" + ", ".join(names) + "}"
            uses.append(f"use {up}{module}::{these};")
    return [*uses, ""] if uses else []


def head(doc, made, *more):
    """The words a generated file opens with."""
    lines = [doc, "", f"Generated mechanically from {made}", *more, ""]
    lines.append("Upstream's copyright and license notice is in `NOTICE`.")
    return [f"//! {ln}".rstrip() for ln in lines] + [""]


def door(flag, what, tool, generate):
    """Run an extractor: `generate(source, pin, manifest)` gives each output
    by its path, and this writes them, or with `--check` holds them to what
    is there."""
    ap = argparse.ArgumentParser(description=sys.modules["__main__"].__doc__)
    ap.add_argument(flag, dest="source", type=pathlib.Path, required=True, help=what)
    ap.add_argument("--check", action="store_true", help="write nothing; fail if a file differs")
    args = ap.parse_args()
    tool = pathlib.Path(tool).resolve().parent
    pin = tomllib.loads((tool / "pin.toml").read_text())
    manifest = tool / "manifest.json"
    manifest = json.loads(manifest.read_text()) if manifest.exists() else {}
    stale = 0
    for output, content in generate(args.source, pin, manifest).items():
        out = ROOT / output
        if not exported(output):
            content = gated(output, content)
        same = out.exists() and out.read_text() == content
        if not args.check:
            out.write_text(content)
        stale += args.check and not same
        print("same" if same else "out of date" if args.check else "wrote", output)
    return 1 if stale else 0
