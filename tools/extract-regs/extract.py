#!/usr/bin/env python3
"""Mechanically extract register offsets, bitfields, firmware constants,
golden-setting tables, and clear-state extents from a pinned Linux amdgpu tree
into plain Rust files.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import subprocess
import sys
import tempfile
import tomllib
from typing import Dict, List, Optional, Tuple


DEFINE_RE = re.compile(r"^\s*#\s*define\s+([A-Za-z_][A-Za-z0-9_]*)(?:\s+(.*))?$")
ENUM_START_RE = re.compile(r"\benum\b(?:\s+[A-Za-z_][A-Za-z0-9_]*)?\s*\{")
GOLDEN_ENTRY_RE = re.compile(
    r"SOC15_REG_GOLDEN_VALUE\s*\(\s*([A-Za-z0-9_]+)\s*,\s*([0-9]+)\s*,\s*([A-Za-z0-9_]+)\s*,\s*([^,]+)\s*,\s*([^)]+)\s*\)"
)
CS_EXTENT_RE = re.compile(
    r"\{\s*([A-Za-z_][A-Za-z0-9_]*)\s*,\s*(0[xX][0-9a-fA-F]+|\d+)\s*,\s*(0[xX][0-9a-fA-F]+|\d+)\s*\}"
)
PAIR_ENTRY_RE = re.compile(r"\{\s*(0[xX][0-9a-fA-F]+|\d+)\s*,\s*(0[xX][0-9a-fA-F]+|\d+)\s*\}")


def strip_comments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    text = re.sub(r"//[^\n]*", "", text)
    return text


def eval_c_expr(expr: str, env: Dict[str, int]) -> Optional[int]:
    s = strip_comments(expr).strip()
    if not s:
        return None
    # Remove simple C scalar casts like (uint32_t), (uint64_t), (unsigned), (u32)
    s = re.sub(
        r"\(\s*(?:unsigned(?:\s+int|\s+long(?:\s+long)?)?|uint(?:8|16|32|64)_t|u(?:8|16|32|64)|int)\s*\)",
        "",
        s,
    )
    # Remove C integer suffixes (U, L, UL, ULL, LL)
    s = re.sub(r"\b(0[xX][0-9a-fA-F]+|\d+)[uUlL]+\b", r"\1", s)
    # Replace BIT(x) / BIT_ULL(x) with (1 << (x))
    s = re.sub(r"\bBIT(?:_ULL)?\s*\(([^()]+)\)", r"(1 << (\1))", s)

    # Replace known identifiers from env, preserving hex literals
    def repl(m: re.Match[str]) -> str:
        tok = m.group(0)
        if tok.startswith(("0x", "0X")):
            return tok
        if tok in env:
            return str(env[tok])
        return tok

    s = re.sub(r"\b0[xX][0-9a-fA-F]+\b|\b[A-Za-z_][A-Za-z0-9_]*\b", repl, s)
    # Reject any remaining non-hex identifiers
    without_hex = re.sub(r"\b0[xX][0-9a-fA-F]+\b", "0", s)
    if re.search(r"[A-Za-z_]", without_hex):
        return None
    if not re.fullmatch(r"[0-9a-fA-FxX\s\+\-\*\/\%\&\|\^\~\<\>\(\)]+", s):
        return None
    try:
        val = eval(s, {"__builtins__": None}, {})
    except Exception:
        return None
    return int(val) if isinstance(val, int) else None


def parse_header(path: pathlib.Path, seed_env: Optional[Dict[str, int]] = None) -> Dict[str, int]:
    raw = path.read_text(encoding="utf-8", errors="replace")
    joined = re.sub(r"\\\r?\n", " ", raw)
    env: Dict[str, int] = dict(seed_env) if seed_env else {}

    # Pass 1: #defines
    unresolved: List[Tuple[str, str]] = []
    for line in joined.splitlines():
        m = DEFINE_RE.match(line)
        if not m or not m.group(2):
            continue
        name, val_expr = m.group(1), m.group(2).strip()
        v = eval_c_expr(val_expr, env)
        if v is not None:
            env[name] = v
        else:
            unresolved.append((name, val_expr))

    # Pass 2: enums
    clean = strip_comments(joined)
    pos = 0
    while True:
        m = ENUM_START_RE.search(clean, pos)
        if not m:
            break
        start = m.end()
        depth = 1
        i = start
        while i < len(clean) and depth > 0:
            if clean[i] == "{":
                depth += 1
            elif clean[i] == "}":
                depth -= 1
            i += 1
        body = clean[start : i - 1]
        pos = i
        cur = 0
        for entry in body.split(","):
            entry = entry.strip()
            if not entry or entry.startswith("#"):
                continue
            lines = [
                ln.strip()
                for ln in entry.splitlines()
                if ln.strip() and not ln.strip().startswith("#")
            ]
            entry = " ".join(lines)
            if not entry:
                continue
            if "=" in entry:
                lhs, rhs = entry.split("=", 1)
                lhs = lhs.strip()
                if not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", lhs):
                    continue
                v = eval_c_expr(rhs, env)
                if v is not None:
                    env[lhs] = v
                    cur = v + 1
            else:
                if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", entry):
                    env[entry] = cur
                    cur += 1

    # Pass 3: retry unresolved #defines (some reference enum values or later defines)
    for _ in range(4):
        next_unresolved = []
        for name, val_expr in unresolved:
            v = eval_c_expr(val_expr, env)
            if v is not None:
                env[name] = v
            else:
                next_unresolved.append((name, val_expr))
        if len(next_unresolved) == len(unresolved):
            break
        unresolved = next_unresolved

    return env


def parse_golden_table(
    source_path: pathlib.Path,
    array_name: str,
    reg_env: Dict[str, int],
) -> List[Tuple[str, int, int, int, int]]:
    """Extract `SOC15_REG_GOLDEN_VALUE(...)` tuples from a named C array."""
    clean = strip_comments(source_path.read_text(encoding="utf-8", errors="replace"))
    pat = re.compile(
        rf"\b{re.escape(array_name)}\s*\[\s*\]\s*=\s*\{{(.*?)\}}\s*;",
        flags=re.S,
    )
    m = pat.search(clean)
    if not m:
        raise SystemExit(f"Golden array {array_name} not found in {source_path}")
    body = m.group(1)
    out: List[Tuple[str, int, int, int, int]] = []
    for em in GOLDEN_ENTRY_RE.finditer(body):
        reg_c = em.group(3)
        mask_expr = em.group(4)
        val_expr = em.group(5)
        if reg_c not in reg_env or f"{reg_c}_BASE_IDX" not in reg_env:
            raise SystemExit(f"Golden register {reg_c} (or _BASE_IDX) not found for {array_name}")
        mask = eval_c_expr(mask_expr, reg_env)
        val = eval_c_expr(val_expr, reg_env)
        if mask is None or val is None:
            raise SystemExit(f"Could not evaluate golden value for {reg_c} in {array_name}")
        out.append((reg_c, reg_env[f"{reg_c}_BASE_IDX"], reg_env[reg_c], mask, val))
    if not out:
        raise SystemExit(f"Golden array {array_name} in {source_path} had no entries")
    return out


def parse_cs_extents(
    source_path: pathlib.Path,
    array_name: str,
) -> List[Tuple[int, int]]:
    """Extract `(reg_index, reg_count)` clear-state extents and verify all values are zero."""
    clean = strip_comments(source_path.read_text(encoding="utf-8", errors="replace"))
    pat = re.compile(
        rf"\b{re.escape(array_name)}\s*\[\s*\]\s*=\s*\{{(.*?)\}}\s*;",
        flags=re.S,
    )
    m = pat.search(clean)
    if not m:
        raise SystemExit(f"Clear-state array {array_name} not found in {source_path}")
    out: List[Tuple[int, int]] = []
    for em in CS_EXTENT_RE.finditer(m.group(1)):
        def_name = em.group(1)
        reg_index = int(em.group(2), 0)
        reg_count = int(em.group(3), 0)
        # Verify the referenced extent array has length == reg_count and all zero values.
        def_pat = re.compile(
            rf"\b{re.escape(def_name)}\s*\[\s*\]\s*=\s*\{{(.*?)\}}\s*;",
            flags=re.S,
        )
        dm = def_pat.search(clean)
        if not dm:
            raise SystemExit(f"Clear-state data array {def_name} not found in {source_path}")
        vals = [int(tok.strip(), 0) for tok in dm.group(1).split(",") if tok.strip()]
        if len(vals) != reg_count:
            raise SystemExit(f"Clear-state {def_name} has {len(vals)} values, expected {reg_count}")
        if any(v != 0 for v in vals):
            raise SystemExit(
                f"Clear-state {def_name} has non-zero entries; extend extractor to emit values"
            )
        out.append((reg_index, reg_count))
    if not out:
        raise SystemExit(f"Clear-state array {array_name} had no extents")
    return out


def parse_pair_table(
    source_path: pathlib.Path,
    array_name: str,
) -> List[Tuple[int, int]]:
    """Extract `{a, b}` integer pairs from a named C array."""
    clean = strip_comments(source_path.read_text(encoding="utf-8", errors="replace"))
    pat = re.compile(
        rf"\b{re.escape(array_name)}\s*\[\s*\]\s*=\s*\{{(.*?)\}}\s*;",
        flags=re.S,
    )
    m = pat.search(clean)
    if not m:
        raise SystemExit(f"Pair array {array_name} not found in {source_path}")
    out = [(int(em.group(1), 0), int(em.group(2), 0)) for em in PAIR_ENTRY_RE.finditer(m.group(1))]
    if not out:
        raise SystemExit(f"Pair array {array_name} in {source_path} had no entries")
    return out


def excerpt(hdr_path: pathlib.Path, item: str) -> str:
    """`struct name` or `#define NAME` as the header writes it."""
    pattern = (
        rf"^{re.escape(item)}\b.*$"
        if item.startswith("#define ")
        else rf"^{re.escape(item)} \{{$.*?^\}};$"
    )
    m = re.search(pattern, hdr_path.read_text(encoding="utf-8"), re.M | re.S * ("{" in pattern))
    if not m:
        raise SystemExit(f"No {item} in {hdr_path}")
    return m.group(0)


def extract_c_structs(
    linux_dir: pathlib.Path,
    group: dict,
) -> List[str]:
    """Compile a small C probe against a pinned header to emit exact sizeof,
    offsetof, and bitfield (shift, mask) constants. A field marked `width`
    is the pair of its offset and its size in bytes. A bitfield also gets
    `<NAME>_WORD`, the byte offset of the 32-bit word holding it, unless its
    struct is marked `word`: one word, all of it bitfields. A group's
    `defines` stand in for kernel macros the header expects from elsewhere.
    A header that leans on the rest of the kernel names its `excerpt`: the
    structs and defines the probe takes from its text, in order, instead of
    including it. A group's `values` are C expressions in the header's own
    macros, each printed as the constant it names.
    """
    hdr_path = linux_dir / group["header"]
    if not hdr_path.exists():
        raise SystemExit(f"Missing header: {hdr_path}")

    inc_dirs = [hdr_path.parent]
    for rel in group.get("include_dirs", []):
        inc_dirs.append(linux_dir / rel)

    ty = group.get("type", "usize")
    probe_lines = [
        "#include <stdint.h>",
        "#include <stdbool.h>",
        "#include <stddef.h>",
        "#include <stdio.h>",
        "#include <stdlib.h>",
        "#include <string.h>",
        "typedef uint8_t u8; typedef uint16_t u16; typedef uint32_t u32; typedef uint64_t u64;",
        "typedef int8_t s8; typedef int16_t s16; typedef int32_t s32; typedef int64_t s64;",
        "typedef uint16_t __le16; typedef uint32_t __le32; typedef uint64_t __le64;",
        "struct mutex { int _dummy; };",
        "#define __packed __attribute__((packed))",
        "#define __printf(a, b)",
        *(f"#define {d}" for d in group.get("defines", [])),
        *(
            (excerpt(hdr_path, item) for item in group["excerpt"])
            if "excerpt" in group
            else (f'#include "{hdr_path.name}"',)
        ),
        "static void emit_bf(const char *name, const void *buf, size_t sz) {",
        "    const uint8_t *b = (const uint8_t *)buf;",
        "    int found = 0; uint32_t mask = 0; size_t off = 0;",
        "    for (size_t i = 0; i + 4 <= sz; i += 4) {",
        "        uint32_t w = 0; memcpy(&w, b + i, 4);",
        "        if (w != 0) {",
        '            if (found) { fprintf(stderr, "bitfield %s spans words\\n", name); exit(2); }',
        "            found = 1; mask = w; off = i;",
        "        }",
        "    }",
        '    if (!found) { fprintf(stderr, "bitfield %s empty\\n", name); exit(2); }',
        "    unsigned shift = (unsigned)__builtin_ctz(mask);",
        '    printf("BF %s %zu %u %u\\n", name, off, shift, mask);',
        "}",
        "int main(void) {",
    ]

    one_word = set()
    for v in group.get("values", []):
        probe_lines.append(
            f'    printf("VAL {v["rust"]} %llu\\n", (unsigned long long)({v["c"]}));'
        )
    for st in group.get("structs", []):
        c_ty = st["c"]
        prefix = st["prefix"]
        if st.get("size", False):
            probe_lines.append(f'    printf("SIZE {prefix}_SIZE %zu\\n", sizeof({c_ty}));')
        for item in st.get("fields", []):
            if isinstance(item, dict):
                c_field = item["c"]
                r_field = item["rust"]
            else:
                c_field = item
                r_field = item.replace(".", "_").upper()
            if isinstance(item, dict) and item.get("width"):
                probe_lines.append(
                    f'    printf("SPAN {prefix}_{r_field} %zu %zu\\n", offsetof({c_ty}, {c_field}), sizeof((({c_ty} *)0)->{c_field}));'
                )
                continue
            probe_lines.append(
                f'    printf("OFF {prefix}_{r_field} %zu\\n", offsetof({c_ty}, {c_field}));'
            )
        for item in st.get("bitfields", []):
            if isinstance(item, dict):
                c_bf = item["c"]
                r_bf = item["rust"]
            else:
                c_bf = item
                r_bf = item.replace(".", "_").upper()
            probe_lines.append(
                f'    {{ {c_ty} s; memset(&s, 0, sizeof(s)); s.{c_bf} = ~0ULL; emit_bf("{prefix}_{r_bf}", &s, sizeof(s)); }}'
            )
            if st.get("word", False):
                one_word.add(f"{prefix}_{r_bf}")
    probe_lines.append("    return 0;")
    probe_lines.append("}")

    with tempfile.TemporaryDirectory(prefix="stel-extract-") as tmp:
        src = pathlib.Path(tmp) / "probe.c"
        exe = pathlib.Path(tmp) / "probe"
        src.write_text("\n".join(probe_lines) + "\n", encoding="utf-8")
        cmd = ["cc", "-Wno-visibility", "-Wno-unused-variable"]
        for d in inc_dirs:
            cmd.append(f"-I{d}")
        cmd.extend([str(src), "-o", str(exe)])
        res = subprocess.run(cmd, capture_output=True, text=True)
        if res.returncode != 0:
            raise SystemExit(
                f"Failed to compile C struct probe for {group['header']}:\n{res.stderr}"
            )
        run = subprocess.run([str(exe)], capture_output=True, text=True, check=True)

    out_lines: List[str] = []
    for ln in run.stdout.splitlines():
        parts = ln.split()
        kind = parts[0]
        if kind in ("SIZE", "OFF"):
            name, val = parts[1], int(parts[2])
            out_lines.append(f"pub const {name}: {ty} = {val};")
        elif kind == "SPAN":
            name, off, width = parts[1], int(parts[2]), int(parts[3])
            out_lines.append(f"pub const {name}: ({ty}, {ty}) = ({off}, {width});")
        elif kind == "VAL":
            out_lines.append(f"pub const {parts[1]}: {ty} = {fmt_hex(int(parts[2]), ty)};")
        elif kind == "BF":
            name, word, shift, mask = parts[1], int(parts[2]), int(parts[3]), int(parts[4])
            out_lines.append(f"pub const {name}: Field = Field::extracted({shift}, 0x{mask:08x});")
            if name not in one_word:
                out_lines.append(f"pub const {name}_WORD: {ty} = {word};")
            elif word != 0:
                raise SystemExit(f"{name} is not in its struct's one word")
    return out_lines


def fmt_hex(val: int, ty: str) -> str:
    if ty == "u64":
        return f"0x{val & 0xFFFFFFFFFFFFFFFF:016x}"
    if ty == "u16":
        return f"0x{val & 0xFFFF:04x}"
    if ty == "u8":
        return f"0x{val & 0xFF:02x}"
    return f"0x{val & 0xFFFFFFFF:08x}"


def rust_reg_name(c_name: str) -> str:
    if c_name.startswith("reg"):
        return c_name[3:].upper()
    if c_name.startswith("mm"):
        return c_name[2:].upper()
    return c_name.upper()


def rust_const_name(c_name: str) -> str:
    if c_name.startswith("reg"):
        return c_name[3:].upper()
    return c_name.upper()


def instances(group: dict, env: Dict[str, int]) -> List[str]:
    """A block the header lists once per instance, `regHUBP0_...` then
    `regHUBP1_...`, whose group names instance 0's registers: how many
    instances the header has, and how far apart they lie, refused unless
    every register of every instance lies that far on from the last. A
    block whose registers lie at two distances is two groups, the second
    named by its `as`."""
    block = group["instances"]
    row = group.get("as", block)

    def nth(name: str, i: int) -> str:
        other, n = re.subn(rf"^(reg{block}\w*?)0_", rf"\g<1>{i}_", name)
        if n != 1:
            raise SystemExit(f"{name} is not instance 0 of {block}")
        return other

    count = 1
    while all(nth(name, count) in env for name in group["names"]):
        count += 1
    if count < 2 or any(nth(name, count) in env for name in group["names"]):
        raise SystemExit(f"{block}: its registers do not run to the same instance")
    distance = env[nth(group["names"][0], 1)] - env[group["names"][0]]
    for name in group["names"]:
        for i in range(count):
            if env[nth(name, i)] != env[name] + i * distance:
                raise SystemExit(f"{nth(name, i)} is not {i} instances of {distance:#x} on")
            if env.get(f"{nth(name, i)}_BASE_IDX") != env.get(f"{name}_BASE_IDX"):
                raise SystemExit(f"{nth(name, i)} has another base")
    return [
        f"pub const {row}_INSTANCES: u8 = {count};",
        f"pub const {row}_INSTANCE_DWORDS: u32 = 0x{distance:04x};",
    ]


def generate_file(
    entry: dict,
    linux_dir: pathlib.Path,
    cache: Dict[str, Dict[str, int]],
    pin: dict,
) -> str:
    def load(rel: str) -> Dict[str, int]:
        if rel not in cache:
            p = linux_dir / rel
            if not p.exists():
                raise SystemExit(f"Missing header: {p}")
            cache[rel] = parse_header(p)
        return cache[rel]

    def load_with_deps(rel: str, env_headers: List[str]) -> Dict[str, int]:
        if not env_headers:
            return load(rel)
        seed: Dict[str, int] = {}
        for dep in env_headers:
            seed.update(load(dep))
        p = linux_dir / rel
        if not p.exists():
            raise SystemExit(f"Missing header: {p}")
        return parse_header(p, seed_env=seed)

    headers_used: List[str] = []

    def note_header(h: str) -> None:
        if h not in headers_used:
            headers_used.append(h)

    for section in (
        "regs",
        "fields",
        "shifts",
        "consts",
        "golden",
        "cs_extents",
        "c_pairs",
        "c_structs",
    ):
        for group in entry.get(section, []):
            note_header(group["header"])
            for dep in group.get("env_headers", []):
                note_header(dep)
            if "reg_header" in group:
                note_header(group["reg_header"])

    lines: List[str] = [
        f"//! {entry['doc']}",
        "//!",
        f"//! Generated mechanically from Linux {pin['tag']} ({pin['commit']}).",
        "//! Source headers:",
    ]
    for h in headers_used:
        lines.append(f"//! - `{h}`")
    lines.append("//!")
    lines.append("//! Upstream's copyright and license notice is in `NOTICE`.")
    lines.append("")

    # Registers: (base_idx, dword_offset)
    for group in entry.get("regs", []):
        env = load(group["header"])
        has_base = group.get("has_base_idx", True)
        for name in group["names"]:
            if name not in env:
                raise SystemExit(f"Register {name} not found in {group['header']}")
            offset = env[name]
            rname = rust_reg_name(name)
            if has_base:
                base_key = f"{name}_BASE_IDX"
                if base_key not in env:
                    raise SystemExit(f"Register base idx {base_key} not found in {group['header']}")
                base_idx = env[base_key]
                lines.append(
                    f"pub const {rname}: Reg = Reg::extracted({base_idx}, 0x{offset:04x});"
                )
            else:
                lines.append(f"pub const {rname}: u32 = 0x{offset:04x};")
        if "instances" in group:
            lines.extend(instances(group, env))
        lines.append("")

    # Bitfields: (shift, mask)
    for group in entry.get("fields", []):
        env = load(group["header"])
        for spec in group["names"]:
            shift_key = f"{spec}__SHIFT"
            mask_key = f"{spec}_MASK"
            if shift_key not in env or mask_key not in env:
                raise SystemExit(
                    f"Field {spec} ({shift_key} / {mask_key}) not found in {group['header']}"
                )
            shift = env[shift_key]
            mask = env[mask_key]
            rname = spec.replace("__", "_").upper()
            lines.append(f"pub const {rname}: Field = Field::extracted({shift}, 0x{mask:08x});")
        lines.append("")

    # Field shifts of one-argument field macros such as `#define F(x) ((x) << 20)`,
    # taken by evaluating the macro at 1 and refusing anything but one bit.
    for group in entry.get("shifts", []):
        path = linux_dir / group["header"]
        text = re.sub(r"\\\r?\n", " ", path.read_text(encoding="utf-8", errors="replace"))
        for name in group["names"]:
            m = re.search(rf"^\s*#\s*define\s+{re.escape(name)}\((\w+)\)\s+(.*)$", text, re.M)
            if not m:
                raise SystemExit(f"Field macro {name} not found in {group['header']}")
            body = re.sub(rf"\b{m.group(1)}\b", "1", strip_comments(m.group(2)))
            unit = eval_c_expr(body, {})
            if unit is None or unit & (unit - 1):
                raise SystemExit(f"Field macro {name} is not a single-bit shift: {m.group(2)}")
            lines.append(f"pub const {name}_SHIFT: u32 = {unit.bit_length() - 1};")
        lines.append("")

    # Plain constants / enums (supports env_headers for cross-header #define evaluation)
    for group in entry.get("consts", []):
        env = load_with_deps(group["header"], group.get("env_headers", []))
        ty = group.get("type", "u32")
        for item in group["names"]:
            if isinstance(item, dict):
                c_name = item["c"]
                r_name = item["rust"]
            else:
                c_name = item
                r_name = rust_const_name(item)
            if c_name not in env:
                raise SystemExit(f"Constant {c_name} not found in {group['header']}")
            val = env[c_name]
            if ty == "RegAt":
                lines.append(f"pub const {r_name}: RegAt = RegAt::extracted(0x{val:08x});")
            else:
                lines.append(f"pub const {r_name}: {ty} = {fmt_hex(val, ty)};")
        lines.append("")

    # Golden register tables: &[GoldenSetting]
    if entry.get("golden"):
        lines.extend(
            [
                "#[derive(Clone, Copy)]",
                "pub struct GoldenSetting {",
                "    pub reg: Reg,",
                "    pub mask: u32,",
                "    pub value: u32,",
                "}",
                "",
            ]
        )
    for group in entry.get("golden", []):
        reg_env = load(group["reg_header"])
        src_path = linux_dir / group["header"]
        if not src_path.exists():
            raise SystemExit(f"Missing source: {src_path}")
        for item in group["tables"]:
            c_arr = item["c"]
            r_name = item["rust"]
            entries = parse_golden_table(src_path, c_arr, reg_env)
            lines.append(f"pub const {r_name}: &[GoldenSetting] = &[")
            for _reg_c, base_idx, off, mask, val in entries:
                lines.append(
                    f"    GoldenSetting {{ reg: Reg::extracted({base_idx}, 0x{off:04x}), "
                    f"mask: 0x{mask:08x}, value: 0x{val:08x} }},"
                )
            lines.append("];")
        lines.append("")

    # Clear-state zeroed extents: &[(reg_index, reg_count)]
    for group in entry.get("cs_extents", []):
        src_path = linux_dir / group["header"]
        if not src_path.exists():
            raise SystemExit(f"Missing source: {src_path}")
        for item in group["tables"]:
            c_arr = item["c"]
            r_name = item["rust"]
            extents = parse_cs_extents(src_path, c_arr)
            lines.append(f"pub const {r_name}: &[(u32, u32)] = &[")
            for reg_idx, reg_cnt in extents:
                lines.append(f"    (0x{reg_idx:08x}, {reg_cnt}),")
            lines.append("];")
        lines.append("")

    # Pair tables: &[(u16, u8)] (e.g., kicker_device_list)
    for group in entry.get("c_pairs", []):
        src_path = linux_dir / group["header"]
        if not src_path.exists():
            raise SystemExit(f"Missing source: {src_path}")
        for item in group["tables"]:
            c_arr = item["c"]
            r_name = item["rust"]
            t0, t1 = item.get("types", ["u16", "u8"])
            pairs = parse_pair_table(src_path, c_arr)
            lines.append(f"pub const {r_name}: &[({t0}, {t1})] = &[")
            for a, b in pairs:
                lines.append(f"    ({fmt_hex(a, t0)}, {fmt_hex(b, t1)}),")
            lines.append("];")
        lines.append("")

    # C struct sizeof / offsetof / bitfield (shift, mask) compiled via cc
    for group in entry.get("c_structs", []):
        lines.extend(extract_c_structs(linux_dir, group))
        lines.append("")

    names = [ln.split()[2].rstrip(":") for ln in lines if ln.startswith("pub const ")]
    dupes = sorted({n for n in names if names.count(n) > 1})
    if dupes:
        raise SystemExit(f"{entry['output']}: duplicate constant names {dupes}")

    while len(lines) >= 2 and lines[-1] == "" and lines[-2] == "":
        lines.pop()
    # The register and field types live at the core's root, which the table reaches from its depth.
    body = "\n".join(lines)
    types = [t for t in ("Field", "Reg", "RegAt") if f"{t}::extracted(" in body]
    if types:
        up = "super::" * len(pathlib.PurePath(entry["output"]).relative_to("core/src").parts)
        names = types[0] if len(types) == 1 else "{" + ", ".join(types) + "}"
        lines.insert(lines.index("") + 1, f"use {up}reg::{names};\n")
    return "\n".join(lines).rstrip() + "\n"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--linux",
        type=pathlib.Path,
        required=True,
        help="Path to the pinned Linux tree",
    )
    ap.add_argument(
        "--check",
        action="store_true",
        help="Verify generated files match disk without writing",
    )
    args = ap.parse_args()

    tool_dir = pathlib.Path(__file__).resolve().parent
    repo_root = tool_dir.parent.parent
    pin = tomllib.loads((tool_dir / "pin.toml").read_text(encoding="utf-8"))
    manifest = json.loads((tool_dir / "manifest.json").read_text(encoding="utf-8"))

    cache: Dict[str, Dict[str, int]] = {}
    mismatches: List[str] = []

    for entry in manifest["files"]:
        out_path = repo_root / entry["output"]
        content = generate_file(entry, args.linux, cache, pin)
        # A table in a module its crate keeps to itself is not exported.
        if entry.get("crate_private"):
            content = re.sub(r"^pub ", "pub(crate) ", content, flags=re.M)
        # What only the model of the card reads is compiled only with it.
        for name in entry.get("model_only", []):
            item = rf"^(pub(?:\(crate\))? const {name}:)"
            content, n = re.subn(
                item, r'#[cfg(any(test, feature = "mock"))]\n\1', content, flags=re.M
            )
            if n != 1:
                raise SystemExit(f"{entry['output']}: no one constant named {name}")
        if args.check:
            existing = out_path.read_text(encoding="utf-8") if out_path.exists() else None
            if existing != content:
                mismatches.append(entry["output"])
        else:
            out_path.parent.mkdir(parents=True, exist_ok=True)
            out_path.write_text(content, encoding="utf-8")
            print(f"wrote {entry['output']}")

    if args.check:
        if mismatches:
            print("Out-of-date generated files:", file=sys.stderr)
            for m in mismatches:
                print(f"  {m}", file=sys.stderr)
            return 1
        print(f"verified {len(manifest['files'])} generated files")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
