"""C headers read for their facts: what each `#define` and enumerant is worth,
and where a struct's fields lie, as `cc` lays them out."""

import functools
import pathlib
import re
import subprocess
import tempfile

import extracted

DEFINE = re.compile(r"^[ \t]*#[ \t]*define[ \t]+(\w+)[ \t]+(.+)$", re.M)
CASTS = re.compile(r"\(\s*(?:unsigned(?:\s+int|\s+long(?:\s+long)?)?|u?int(?:\d+_t)?|u\d+)\s*\)")
MEMBER = re.compile(r"(\w+)((?:\s*\[[^\]]*\])*)\s*(?:__\w+\(\w+\)\s*|\)\s*)?(:\s*\d+)?\s*(?=[;,])")
RUST_HEX = {"u8": 2, "u16": 4, "u32": 8, "u64": 16}


def bare(text):
    return re.sub(r"/\*.*?\*/|//[^\n]*", "", text, flags=re.S)


def worth(expr, env):
    """A C constant expression's value, or None where a name in it has none."""
    plain = re.fullmatch(r"(0[xX][0-9a-fA-F]+|0|[1-9]\d*)[uUlL]*", expr)
    if plain:
        return int(plain[1], 0)
    s = CASTS.sub("", bare(expr))
    s = re.sub(r"\b(0[xX][0-9a-fA-F]+|\d+)[uUlL]+\b", r"\1", s)
    s = re.sub(r"\bBIT(?:_ULL)?\s*\(([^()]+)\)", r"(1 << (\1))", s)
    s = re.sub(r"\b[A-Za-z_]\w*", lambda m: str(env.get(m[0], m[0])), s)
    if not re.fullmatch(r"(?:0[xX][0-9a-fA-F]+|\d+|[\s+\-*/%&|^~<>()])+", s):
        return None
    try:
        return int(eval(s, {"__builtins__": None}, {}))
    except (SyntaxError, TypeError, ZeroDivisionError):
        return None


@functools.cache
def values(path, *seeds):
    """Each define and enumerant of a header that is worth a number, those
    of `seeds` known to it but not its own."""
    text = re.sub(r"\\\r?\n", " ", path.read_text(errors="replace"))
    known = {}
    for seed in seeds:
        known.update(values(seed))
    own = {}
    waiting = DEFINE.findall(text)

    def settle():
        nonlocal waiting
        left = []
        for name, expr in waiting:
            v = worth(expr, known)
            if v is None:
                left.append((name, expr))
            else:
                known[name] = own[name] = v
        moved, waiting = len(left) < len(waiting), left
        return moved

    settle()
    clean = re.sub(r"^\s*#.*$", "", bare(text), flags=re.M)
    for m in re.finditer(r"\benum\b(?:\s+\w+)?\s*\{", clean):
        following = 0
        for entry in clean[m.end() : extracted.block(clean, m.start()) - 1].split(","):
            name, _, expr = (p.strip() for p in entry.partition("="))
            v = worth(expr, known) if expr else following
            if re.fullmatch(r"[A-Za-z_]\w*", name) and v is not None:
                known[name] = own[name] = v
                following = v + 1
    while settle():
        pass
    return own


def literal(value, ty):
    return (
        f"0x{value & (1 << 4 * RUST_HEX[ty]) - 1:0{RUST_HEX[ty]}x}"
        if ty in RUST_HEX
        else f"{value}"
    )


def body(text, c):
    """What the braces of a struct or union hold: `struct tag`, or a typedef's name."""
    tagged = re.search(rf"\b{c}\s*(?:__packed\s*)?\{{", text)
    if tagged:
        return text[tagged.start() : extracted.block(text, tagged.start())]
    for m in re.finditer(r"\btypedef\s+(?:struct|union)[^{;]*\{", text):
        end = extracted.block(text, m.start())
        if re.match(rf"\s*{c}\s*;", text[end:]):
            return text[m.start() : end]
    raise SystemExit(f"no {c}")


def excerpt(text, item):
    """A define, a tagged struct or a typedef, whole, as a header writes it."""
    if item.startswith("#define "):
        m = re.search(rf"^{re.escape(item)}\b.*$", text, re.M)
    elif " " in item:
        m = re.search(rf"^{item}\s*\{{$.*?^\}};$", text, re.M | re.S)
    else:
        m = re.search(rf"^typedef (?:(?!^typedef ).)*?^\}}\s*{item};$", text, re.M | re.S)
    if not m:
        raise SystemExit(f"no {item}")
    return m[0]


PROBE = """
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
typedef uint8_t u8; typedef uint16_t u16; typedef uint32_t u32; typedef uint64_t u64;
typedef int8_t s8; typedef int16_t s16; typedef int32_t s32; typedef int64_t s64;
typedef uint16_t __le16; typedef uint32_t __le32; typedef uint64_t __le64;
struct mutex { int _dummy; };
#define __packed __attribute__((packed))
#define __printf(a, b)
#define BITS(name, type, field) do { type s; uint32_t w[sizeof s / 4]; size_t i = 0; \\
    memset(&s, 0, sizeof s); s.field = ~0ULL; memcpy(w, &s, sizeof w); \\
    while (!w[i]) i++; \\
    printf(name " bits %zu %d %u\\n", 4 * i, __builtin_ctz(w[i]), w[i]); } while (0)
"""


def layouts(root, spec, wanted):
    """The facts of a header's structs that `wanted` names, `<PREFIX>_<FIELD>`
    each, and how a field is said depends on `spec`:

    - `offset`: its byte offset, and `<PREFIX>_SIZE` the struct's;
    - `span`: (offset, bytes), or for an array how its elements lie, and
      `<PREFIX>_BYTES` the struct's. The elements are the first dimension's,
      or with `rows` those of every dimension but the last.

    A bitfield is a `Field`, and `<NAME>_WORD` the offset of the word it is
    in. A field is found by its name, less a `strip` they all share, or by
    the C a struct's own table gives for it. A header that leans on the rest
    of its tree names its `excerpt`, taken from its text in order; `defines`
    stand in for what it expects from elsewhere, `prelude` is C of the
    manifest's own, and `values` are C expressions, each a fact."""
    path = root / spec["header"]
    raw = path.read_text(errors="replace")
    text = bare(raw)
    ty, span = spec.get("type", "usize"), spec.get("say") == "span"
    probe = [f"#define {d}" for d in spec.get("defines", [])]
    for header, names in spec.get("defines_of", {}).items():
        probe += [excerpt((root / header).read_text(), f"#define {n}") for n in names]
    probe += spec.get("prelude", [])
    probe += (
        [excerpt(raw, i) for i in spec["excerpt"]] if "excerpt" in spec else [f'#include "{path}"']
    )
    for source, names in spec.get("functions", {}).items():
        probe += [function((root / source).read_text(), n) for n in names]
    probe.append("int main(void) {")
    types = {}
    for name, (c, *of) in spec.get("values", {}).items():
        types[name] = of[0] if of else ty
        probe.append(f'printf("{name} at %llu\\n", (unsigned long long)({c}));')
    for prefix, c in sorted(spec.get("structs", {}).items(), key=lambda s: -len(s[0])):
        own = {"C": c} if isinstance(c, str) else c
        c, strip = own["C"], own.get("strip", "")
        members = {
            re.sub(rf"^{strip}|_", "", n).upper(): (n, dims.count("["), bits)
            for n, dims, bits in MEMBER.findall(body(text, c))
        }
        for name in wanted:
            field = name.removeprefix(f"{prefix}_")
            if field == name or name in types:
                continue
            word = field.endswith("_WORD") and field.removesuffix("_WORD")
            at, dims, bits = members.get((word or field).replace("_", ""), (None, 0, ""))
            at = own.get(word or field, at)
            types[name] = ty
            if field == ("BYTES" if span else "SIZE"):
                probe.append(f'printf("{name} at %zu\\n", sizeof({c}));')
            elif at is None:
                del types[name]
            elif bits or at in own.get("bits", []):
                probe.append(f'BITS("{name}", {c}, {at});')
            elif span:
                dims = 0 if at in own.get("whole", []) else dims
                one = (
                    at
                    if "[" in at
                    else at + "[0]" * (dims - 1 if own.get("rows") else min(dims, 1))
                )
                whole = one.replace("[0]", "")
                size = f"sizeof((({c} *)0)->{one})"
                probe.append(
                    f'printf("{name} {"array" if one != whole else "span"} %zu %zu %zu\\n", '
                    f"offsetof({c}, {one}), {size}, sizeof((({c} *)0)->{whole}) / {size});"
                )
            elif own.get("spans"):
                probe.append(
                    f'printf("{name} span %zu %zu\\n", offsetof({c}, {at}), sizeof((({c} *)0)->{at}));'
                )
            else:
                probe.append(f'printf("{name} at %zu\\n", offsetof({c}, {at}));')
    facts = {}
    for name, kind, *v in run_c(PROBE + "\n".join(probe) + "\nreturn 0; }\n", path.parent):
        v = [int(x) for x in v]
        if kind == "at":
            facts[name] = (types[name], literal(v[0], types[name]) if ty != "usize" else f"{v[0]}")
        elif kind == "span":
            facts[name] = (f"({ty}, {ty})", f"({v[0]}, {v[1]})")
        elif kind == "array":
            facts[name] = (
                "ArrayField",
                f"ArrayField {{ offset: {v[0]}, bytes: {v[1]}, count: {v[2]} }}",
            )
        elif name.endswith("_WORD"):
            facts[name] = (ty, f"{v[0]}")
        else:
            facts[name] = ("Field", f"Field::extracted({v[1]}, 0x{v[2]:08x})")
    return facts


def function(text, name):
    """A C function definition's text, from its return type to its closing
    brace at the start of a line."""
    m = re.search(rf"^\w[\w ]*\s\**{name}\([^;{{]*\)\s*\{{", text, re.M)
    if not m:
        raise SystemExit(f"{name} not found")
    return text[m.start() : text.index("\n}\n", m.start()) + 3]


def run_c(text, *include, flags=(), args=()):
    """What a C program prints, a line as its words."""
    with tempfile.TemporaryDirectory(prefix="stel-probe-") as tmp:
        src, exe = pathlib.Path(tmp) / "probe.c", pathlib.Path(tmp) / "probe"
        src.write_text(text)
        subprocess.run(
            ["cc", "-w", *flags, *(f"-I{i}" for i in include), str(src), "-o", str(exe)], check=True
        )
        out = subprocess.run(
            [str(exe), *map(str, args)], capture_output=True, text=True, check=True
        )
    return [ln.split() for ln in out.stdout.splitlines()]
