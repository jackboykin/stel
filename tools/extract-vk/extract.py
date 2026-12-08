#!/usr/bin/env python3
"""Extract Vulkan types, enumerants and commands from a pinned vk.xml, and
the video codecs' standard types from its video.xml, into plain Rust, for
the hand-kept list of names in manifest.json, and every format as vk.xml's
`<formats>` describes it.

Every struct and union also gets compile-time checks of its size and of each
field's offset, taken from a C probe compiled against the same pin's
vulkan_core.h, so a wrong mapping cannot build. A run of C bitfields becomes
the 32-bit words that hold it, each bitfield read by a method of its name and
set by that name after `with_`; the size check covers them. A struct of
nothing else starts from `default()`, with none set.
"""

from __future__ import annotations

import argparse
import collections
import json
import pathlib
import re
import subprocess
import sys
import tempfile
import tomllib
import xml.etree.ElementTree as ET

C_TYPES = {
    "void": "c_void",
    "char": "c_char",
    "float": "f32",
    "double": "f64",
    "uint8_t": "u8",
    "uint16_t": "u16",
    "uint32_t": "u32",
    "uint64_t": "u64",
    "int8_t": "i8",
    "int16_t": "i16",
    "int32_t": "i32",
    "int64_t": "i64",
    "size_t": "usize",
    "int": "i32",
}
BASE_TYPES = {
    "VkBool32": "u32",
    "VkFlags": "u32",
    "VkFlags64": "u64",
    "VkDeviceSize": "u64",
    "VkDeviceAddress": "u64",
    "VkSampleMask": "u32",
}
RUST_KEYWORDS = {"type", "fn", "match", "ref", "move", "loop", "in", "as", "impl"}


def for_vulkan(el: ET.Element) -> bool:
    api = el.get("api")
    return api is None or "vulkan" in api.split(",")


class Registry:
    """What the registries given say, read as one: vk.xml, then video.xml."""

    def __init__(self, roots: list[ET.Element]):
        self.types: dict[str, ET.Element] = {}
        for root in roots:
            for t in root.find("types"):
                if t.tag != "type" or not for_vulkan(t):
                    continue
                named = t.find("name") if t.find("name") is not None else t.find("proto/name")
                name = t.get("name") or (named.text if named is not None else None)
                if name:
                    self.types[name] = t
        self.consts: dict[str, str] = {}
        self.enumerants: dict[str, int] = {}
        self.parent: dict[str, str] = {}
        self.enum_rust: dict[str, str] = {}
        self.aliases: dict[str, str] = {}
        # An extension's own name and spec version.
        self.ext_consts: dict[str, str] = {}
        self.commands: dict[str, ET.Element] = {}
        for root in roots:
            for enums in root.iter("enums"):
                kind = enums.get("type")
                if kind == "bitmask":
                    self.enum_rust[enums.get("name")] = (
                        "u64" if enums.get("bitwidth") == "64" else "u32"
                    )
                elif kind == "enum":
                    self.enum_rust[enums.get("name")] = "i32"
                for e in enums.iter("enum"):
                    if not for_vulkan(e):
                        continue
                    name = e.get("name")
                    if e.get("alias"):
                        self.aliases[name] = e.get("alias")
                    elif enums.get("name") == "API Constants":
                        self.consts[name] = (e.get("type"), e.get("value"))
                    else:
                        self.enumerants[name] = self.value(e, None)
                        self.parent[name] = enums.get("name")
            for ext in root.iter("extension"):
                for e in ext.iter("enum"):
                    if e.get("extends") is None and e.get("value") is not None:
                        self.ext_consts[e.get("name")] = e.get("value")
            for parent in list(root.iter("feature")) + list(root.iter("extension")):
                if not for_vulkan(parent) and parent.tag == "feature":
                    continue
                ext_number = parent.get("number") if parent.tag == "extension" else None
                for e in parent.iter("enum"):
                    if e.get("extends") is None or not for_vulkan(e):
                        continue
                    name = e.get("name")
                    if e.get("alias"):
                        self.aliases.setdefault(name, e.get("alias"))
                        continue
                    self.enumerants.setdefault(name, self.value(e, ext_number))
                    self.parent.setdefault(name, e.get("extends"))
            for c in root.findall("commands/command"):
                if not for_vulkan(c):
                    continue
                if c.get("alias"):
                    self.aliases[c.get("name")] = c.get("alias")
                    continue
                self.commands[c.find("proto/name").text] = c

    @staticmethod
    def value(e: ET.Element, ext_number: str | None) -> int:
        if e.get("value") is not None:
            v = e.get("value")
            return int(v, 0)
        if e.get("bitpos") is not None:
            return 1 << int(e.get("bitpos"))
        if e.get("offset") is not None:
            number = int(e.get("extnumber") or ext_number)
            v = 1_000_000_000 + (number - 1) * 1000 + int(e.get("offset"))
            return -v if e.get("dir") == "-" else v
        raise SystemExit(f"enum {e.get('name')} has no value")

    def resolve(self, name: str) -> str:
        while name in self.aliases:
            name = self.aliases[name]
        return name


def rust_type(reg: Registry, base: str) -> str:
    if base in C_TYPES:
        return C_TYPES[base]
    if base in BASE_TYPES:
        return BASE_TYPES[base]
    t = reg.types.get(base)
    if t is not None and t.get("category") == "funcpointer":
        # Driver-side callbacks are never called through these types.
        return "*const c_void"
    if t is not None and t.get("category") is None and t.get("requires"):
        # A window system's own object (`wl_display`): the driver holds it
        # only by pointer and hands it back to that system's library.
        return "c_void"
    return base


def member_decl(reg: Registry, m: ET.Element) -> tuple[str, str]:
    """(field name, Rust type) for a <member> or <param>."""
    base = m.find("type").text
    name = m.find("name").text
    # Split at the <name> element itself: its text can recur inside the
    # type's (`int32_t int32[4]`).
    before, after, seen = m.text or "", "", False
    for c in m:
        if c.tag == "name":
            seen = True
            after += c.tail or ""
            continue
        part = ("".join(c.itertext()) if c.tag != "comment" else "") + (c.tail or "")
        if seen:
            after += part
        else:
            before += part
    stars = before.count("*")
    consts = before.count("const")
    ty = rust_type(reg, base)
    if stars == 1:
        ty = f"*{'const' if consts else 'mut'} {ty}"
    elif stars == 2:
        # `const char* const*`: the outer pointer's constness is the last const.
        inner = "const" if consts >= 1 else "mut"
        outer = "const" if consts >= 2 else "mut"
        ty = f"*{outer} *{inner} {ty}"
    if after.strip().startswith("["):
        dims = [d.split("]")[0].strip() for d in after.split("[")[1:]]
        for d in reversed(dims):
            ty = f"[{ty}; {d}]" if d.isdigit() else f"[{ty}; {d} as usize]"
    if ":" in after:
        raise SystemExit(f"bitfield member {name}: not supported")
    rust_name = f"{name}_" if name in RUST_KEYWORDS else name
    return rust_name, ty


def bitfield(m: ET.Element) -> int | None:
    """The width of a bitfield member (`<name>x</name> : 1`), or None."""
    tail = (m.find("name").tail or "").strip()
    return int(tail[1:]) if tail.startswith(":") else None


def emit_type(reg: Registry, name: str, out: list[str], probes: list[str]) -> None:
    t = reg.types.get(name)
    if t is None:
        raise SystemExit(f"type {name} not in vk.xml")
    if t.get("alias"):
        out.append(f"pub type {name} = {t.get('alias')};")
        return
    cat = t.get("category")
    if cat == "handle":
        dispatchable = t.find("type").text == "VK_DEFINE_HANDLE"
        out.append(f"pub type {name} = {'*mut c_void' if dispatchable else 'u64'};")
    elif cat in ("enum",):
        out.append(f"pub type {name} = {reg.enum_rust.get(name, 'i32')};")
    elif cat == "bitmask":
        base = t.find("type").text
        out.append(f"pub type {name} = {BASE_TYPES[base]};")
    elif cat in ("struct", "union"):
        kw = "struct" if cat == "struct" else "union"
        out.append("#[repr(C)]")
        derive = len(out)
        out.append("#[derive(Clone, Copy)]")
        out.append(f"pub {kw} {name} {{")
        fields = []
        field_types = []
        words: list[list[tuple[str, int, int]]] = []
        used = 32
        for m in t.findall("member"):
            if not for_vulkan(m):
                continue
            width = bitfield(m)
            if width is None:
                fname, fty = member_decl(reg, m)
                fields.append((fname, m.find("name").text))
                field_types.append(fty)
                out.append(f"    pub {fname}: {fty},")
                used = 32
                continue
            if m.find("type").text != "uint32_t":
                raise SystemExit(f"{name}: a bitfield not of uint32_t")
            if used + width > 32:
                words.append([])
                out.append(f"    pub bits{len(words) - 1}: u32,")
                used = 0
            words[-1].append((m.find("name").text, used, width))
            used += width
        out.append("}")
        out.append("// SAFETY: every field is `Zeroed`, checked at compile time below.")
        out.append(f"unsafe impl Zeroed for {name} {{}}")
        if field_types:
            checks = " ".join(f"z::<{fty}>();" for fty in field_types)
            out.append(f"const _: fn() = || {{ fn z<T: Zeroed>() {{}} {checks} }};")
        if words:
            if not fields:
                out[derive] = "#[derive(Clone, Copy, Default)]"
            out.append("")
            out.append(f"impl {name} {{")
            for k, word in enumerate(words):
                for field, at, width in word:
                    bits, mask = f"self.bits{k}", (1 << width) - 1
                    shifted = bits + (f" >> {at}" if at else "")
                    ty, read, value = ("u32", f"& {mask}", f"(value & {mask})")
                    if width == 1:
                        ty, read, value = ("bool", "& 1 != 0", "(value as u32)")
                    shl = f" << {at}" if at else ""
                    hole = f"({mask}{shl})" if at else str(mask)
                    out.append(f"    pub const fn {field}(&self) -> {ty} {{")
                    out.append(f"        {shifted} {read}")
                    out.append("    }")
                    out.append(f"    pub const fn with_{field}(mut self, value: {ty}) -> Self {{")
                    out.append(f"        {bits} = {bits} & !{hole} | {value}{shl};")
                    out.append("        self")
                    out.append("    }")
            out.append("}")
        probes.append(f'    printf("SIZE {name} %zu\\n", sizeof({name}));')
        for rust_name, c_name in fields:
            probes.append(
                f'    printf("OFF {name} {rust_name} %zu\\n", offsetof({name}, {c_name}));'
            )
    elif cat == "basetype" and name in BASE_TYPES:
        out.append(f"pub type {name} = {BASE_TYPES[name]};")
    else:
        raise SystemExit(f"type {name}: category {cat} not supported")


def emit_command(reg: Registry, name: str, out: list[str]) -> None:
    c = reg.commands.get(reg.resolve(name))
    if c is None:
        raise SystemExit(f"command {name} not in vk.xml")
    ret = c.find("proto/type").text
    params = [member_decl(reg, p) for p in c.findall("param") if for_vulkan(p)]
    # A C array parameter is a pointer to its first element (every one in
    # vk.xml is const), so it passes as a pointer to the array.
    params = [(n, f"*const {t}" if t.startswith("[") else t) for n, t in params]
    args = ", ".join(f"{n}: {t}" for n, t in params)
    ret_s = "" if ret == "void" else f" -> {rust_type(reg, ret)}"
    out.append(f'pub type PFN_{name} = unsafe extern "system" fn({args}){ret_s};')


DEVICE_HANDLES = {"VkDevice", "VkQueue", "VkCommandBuffer"}


def emit_requires(
    reg: Registry, root: ET.Element, manifest: dict, out: list[str]
) -> list[tuple[str, ET.Element]]:
    """Every version's and named extension's commands, by require block, and
    what each named extension depends on. Returns those versions and
    extensions, each with its element."""
    names = {
        n[: -len("_EXTENSION_NAME")]
        for n in manifest.get("extension_constants", [])
        if n.endswith("_EXTENSION_NAME")
    }
    providers = []
    for f in root.findall("feature"):
        if for_vulkan(f):
            providers.append((f"VK_VERSION_{f.get('number').replace('.', '_')}", f))
    extensions = []
    for e in root.iter("extension"):
        consts = [en.get("name") for en in e.iter("enum")]
        if any(
            c and c.endswith("_EXTENSION_NAME") and c[: -len("_EXTENSION_NAME")] in names
            for c in consts
        ):
            providers.append((e.get("name"), e))
            extensions.append(e)
    out.append("/// The commands a version or extension (`by`) brings, needed once")
    out.append("/// `depends` holds as well (vk.xml's expression: `,` is or, `+` is and;")
    out.append("/// empty when unconditional). Device commands are those whose first")
    out.append("/// parameter is a device, queue or command buffer.")
    out.append("pub struct Require {")
    out.append("    pub by: &'static str,")
    out.append("    pub depends: &'static str,")
    out.append("    pub instance: &'static [&'static str],")
    out.append("    pub device: &'static [&'static str],")
    out.append("}")
    out.append("")
    out.append("pub const REQUIRES: &[Require] = &[")
    for by, el in providers:
        for r in el.findall("require"):
            if not for_vulkan(r):
                continue
            cmds = [c.get("name") for c in r.findall("command") if for_vulkan(c)]
            if not cmds:
                continue
            level = {"instance": [], "device": []}
            for c in cmds:
                first = reg.commands[reg.resolve(c)].find("param/type").text
                level["device" if first in DEVICE_HANDLES else "instance"].append(c)
            lists = {k: ", ".join(f'"{c}"' for c in v) for k, v in level.items()}
            out.append(
                f'    Require {{ by: "{by}", depends: "{r.get("depends") or ""}", '
                f"instance: &[{lists['instance']}], device: &[{lists['device']}] }},"
            )
    out.append("];")
    out.append("")
    out.append("/// What an extension needs beside it, as a vk.xml expression.")
    out.append("pub const EXTENSION_DEPENDS: &[(&str, &str)] = &[")
    for e in extensions:
        out.append(f'    ("{e.get("name")}", "{e.get("depends") or ""}"),')
    out.append("];")
    out.append("")
    return providers


AGGREGATE = re.compile(r"VkPhysicalDeviceVulkan\d+Features")


def feature_structs(reg: Registry, root: ET.Element) -> dict[str, list[str]]:
    """Every structure of features by name, with its members named as
    features: `VkPhysicalDeviceFeatures`, then each structure a device can be
    asked for (`structextends` `VkPhysicalDeviceFeatures2`).

    A feature is a member of a structure, and structures do not share one,
    but for a version's gathered structure (`VkPhysicalDeviceVulkan12Features`),
    whose member is the same-named member of the core structure it was
    gathered from. So a feature is named as its member, and a vendor's
    structure whose member's name is in use elsewhere has the vendor after it.
    """
    tags = sorted((t.get("name") for t in root.find("tags")), key=len, reverse=True)
    # A structure is Vulkan's when a version or an extension of Vulkan's asks
    # for it; the rest are Vulkan SC's own, or of extensions switched off.
    asked = {
        t.get("name")
        for p in list(root.findall("feature")) + list(root.iter("extension"))
        if "vulkan" in (p.get("api") or p.get("supported")).split(",")
        for t in p.iter("type")
    }
    members: dict[str, list[str]] = {}
    core = ["VkPhysicalDeviceFeatures"]
    for name in core + list(reg.types):
        t = reg.types[name]
        extends = (t.get("structextends") or "").split(",")
        if name in members or t.get("alias") or name not in asked:
            continue
        if name not in core and "VkPhysicalDeviceFeatures2" not in extends:
            continue
        fields = [m for m in t.findall("member") if for_vulkan(m)]
        if name not in core:
            if [m.find("name").text for m in fields[:2]] != ["sType", "pNext"]:
                raise SystemExit(f"feature structure {name} has no header")
            fields = fields[2:]
        if any(m.find("type").text != "VkBool32" or "[" in "".join(m.itertext()) for m in fields):
            raise SystemExit(f"feature structure {name} holds more than VkBool32s")
        members[name] = [m.find("name").text for m in fields]

    def vendor(struct: str) -> str | None:
        return next((t for t in tags if struct.endswith(t)), None)

    plain = collections.Counter(
        m for s, ms in members.items() if not vendor(s) and not AGGREGATE.fullmatch(s) for m in ms
    )
    shared = sorted(m for m, n in plain.items() if n > 1)
    if shared:
        raise SystemExit(f"core feature structures share the members {shared}")
    plain.update(m for s, ms in members.items() if AGGREGATE.fullmatch(s) for m in ms)
    vendored = collections.Counter(m for s, ms in members.items() if vendor(s) for m in ms)
    named: dict[str, list[str]] = {}
    owner: dict[str, str] = {}
    for s, ms in members.items():
        v = vendor(s)
        named[s] = [f"{m}_{v}" if v and (m in plain or vendored[m] > 1) else m for m in ms]
        for f in named[s] if v else []:
            if owner.setdefault(f, s) != s:
                raise SystemExit(f"{owner[f]} and {s} both have a feature {f}")
    return named


def emit_features(
    reg: Registry, root: ET.Element, providers: list[tuple[str, ET.Element]], out: list[str]
) -> None:
    structs = feature_structs(reg, root)
    features = list(dict.fromkeys(f for fs in structs.values() for f in fs))

    def listed(fs: list[str]) -> str:
        return ", ".join(f"F::{f}" for f in fs)

    def feature(struct: str, member: str) -> str:
        t = reg.types.get(struct)
        struct = t.get("alias") if t is not None and t.get("alias") else struct
        members = [m.find("name").text for m in reg.types[struct].findall("member")]
        members = [m for m in members if m not in ("sType", "pNext")]
        return structs[struct][members.index(member)]

    out.append("/// A feature a device may offer, named as the structure member that")
    out.append("/// says it. A member of a version's gathered structure")
    out.append("/// (`VkPhysicalDeviceVulkan12Features`) is the same-named member of the")
    out.append("/// core structure it was gathered from; a vendor's structure whose")
    out.append("/// member's name is in use elsewhere has the vendor after it.")
    out.append("#[derive(Clone, Copy, PartialEq, Eq, Debug)]")
    out.append("pub enum Feature {")
    out += [f"    {f}," for f in features]
    out.append("}")
    out.append("")
    out.append("impl Feature {")
    out.append(f"    pub const COUNT: usize = {len(features)};")
    out.append("}")
    out.append("")
    out.append("use Feature as F;")
    out.append("")
    out.append("/// `VkPhysicalDeviceFeatures`, member by member: every one a `VkBool32`.")
    core = structs["VkPhysicalDeviceFeatures"]
    out.append(f"pub const CORE_FEATURES: &[Feature] = &[{listed(core)}];")
    out.append("")
    out.append("/// Every feature structure a device can be asked for (`structextends`")
    out.append("/// `VkPhysicalDeviceFeatures2`, and that one) by its type, and its")
    out.append("/// members after the header, every one a `VkBool32`.")
    out.append("pub const FEATURE_STRUCTS: &[(VkStructureType, &[Feature])] = &[")
    features2 = reg.enumerants["VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2"]
    out.append(f"    ({features2}, CORE_FEATURES),")
    for name, fs in structs.items():
        if fs is core:
            continue
        stype = reg.types[name].find("member").get("values")
        out.append(f"    ({reg.enumerants[reg.resolve(stype)]}, &[{listed(fs)}]),")
    out.append("];")
    out.append("")
    out.append("/// What a mandate waits on: an extension offered, or a feature.")
    out.append("pub enum Term {")
    out.append("    Extension(&'static str),")
    out.append("    Feature(Feature),")
    out.append("}")
    out.append("")
    out.append("/// A feature `by` (a version or an extension) makes mandatory: one of")
    out.append("/// `any`, once one of `when` holds, or always when `when` is empty.")
    out.append("pub struct Mandate {")
    out.append("    pub by: &'static str,")
    out.append("    pub when: &'static [Term],")
    out.append("    pub any: &'static [Feature],")
    out.append("}")
    out.append("")
    out.append("pub const MANDATES: &[Mandate] = &[")
    for by, el in providers:
        rows = []
        for r in el.findall("require"):
            if not for_vulkan(r):
                continue
            depends = r.get("depends") or ""
            if r.find("feature") is not None and re.search(r"[+()]", depends):
                raise SystemExit(f"{by}: features wait on {depends}, more than a list of or")
            when = []
            for term in filter(None, depends.split(",")):
                struct, _, member = term.partition("::")
                when.append(
                    f"Term::Feature(F::{feature(struct, member)})"
                    if member
                    else f'Term::Extension("{term}")'
                )
            for f in r.findall("feature"):
                any_of = [feature(f.get("struct"), m) for m in f.get("name").split(",")]
                rows.append((", ".join(when), listed(any_of)))
        for when, any_of in dict.fromkeys(rows):
            out.append(f'    Mandate {{ by: "{by}", when: &[{when}], any: &[{any_of}] }},')
    out.append("];")
    out.append("")


NUMERIC_FORMATS = {
    "UNORM": "Unorm",
    "SNORM": "Snorm",
    "USCALED": "Uscaled",
    "SSCALED": "Sscaled",
    "UINT": "Uint",
    "SINT": "Sint",
    "UFLOAT": "Ufloat",
    "SFLOAT": "Sfloat",
    "SRGB": "Srgb",
    "SFIXED5": "Sfixed5",
    "BOOL": "Bool",
}
COMPONENTS = ("R", "G", "B", "A", "D", "S")
COMPRESSIONS = {
    "BC": "Bc",
    "ETC2": "Etc2",
    "EAC": "Eac",
    "ASTC LDR": "AstcLdr",
    "ASTC HDR": "AstcHdr",
    "PVRTC": "Pvrtc",
}
CHROMAS = ("420", "422", "444")


def emit_formats(reg: Registry, root: ET.Element, out: list[str]) -> None:
    """Every Vulkan format as `<formats>` describes it, in VkFormat order."""

    def closed(table, value: str, what: str, name: str) -> str:
        if value not in table:
            raise SystemExit(f"{name}: {what} {value!r} is new to this extractor")
        return table[value] if isinstance(table, dict) else value

    def option(v: str | None) -> str:
        return "None" if v is None else f"Some({v})"

    rows = []
    for f in root.find("formats"):
        name = f.get("name")
        if name not in reg.enumerants:
            continue
        extent = (f.get("blockExtent") or "1,1,1").split(",")
        if len(extent) != 3:
            raise SystemExit(f"{name}: block extent {extent}")
        components = []
        for c in f.findall("component"):
            bits = c.get("bits")
            components.append(
                f"Component {{ name: ComponentName::{closed(COMPONENTS, c.get('name'), 'component', name)}, "
                f"bits: {'None' if bits == 'compressed' else f'Some({int(bits)})'}, "
                f"numeric_format: NumericFormat::{closed(NUMERIC_FORMATS, c.get('numericFormat'), 'numeric format', name)}, "
                f"plane: {option(c.get('planeIndex'))} }}"
            )
        planes = [
            f"Plane {{ index: {p.get('index')}, width_divisor: {p.get('widthDivisor')}, "
            f"height_divisor: {p.get('heightDivisor')}, "
            f"compatible: {reg.enumerants[p.get('compatible')]} }}"
            for p in f.findall("plane")
        ]
        compressed = f.get("compressed")
        chroma = f.get("chroma")
        rows.append(
            (
                reg.enumerants[name],
                f'FormatDesc {{ format: {reg.enumerants[name]}, name: "{name}", '
                f'class: "{f.get("class")}", block_size: {f.get("blockSize")}, '
                f"texels_per_block: {f.get('texelsPerBlock')}, "
                f"block_extent: [{', '.join(str(int(e)) for e in extent)}], "
                f"packed: {option(f.get('packed'))}, "
                f"compressed: {option(compressed and 'Compression::' + closed(COMPRESSIONS, compressed, 'compression', name))}, "
                f"chroma: {option(chroma and 'Chroma::C' + closed(CHROMAS, chroma, 'chroma', name))}, "
                f"components: &[{', '.join(components)}], planes: &[{', '.join(planes)}] }},",
            )
        )
    rows.sort()
    if len({v for v, _ in rows}) != len(rows):
        raise SystemExit("two formats share a VkFormat value")
    out += [
        "/// A format as vk.xml's `<formats>` describes it. `block_size` is the",
        "/// bytes of one texel block, which holds `texels_per_block` texels over",
        "/// `block_extent` (width, height, depth; 1, 1, 1 when not compressed).",
        "/// `packed` is the bits of the word a packed format's components share.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct FormatDesc {",
        "    pub format: VkFormat,",
        "    pub name: &'static str,",
        "    pub class: &'static str,",
        "    pub block_size: u8,",
        "    pub texels_per_block: u8,",
        "    pub block_extent: [u8; 3],",
        "    pub packed: Option<u8>,",
        "    pub compressed: Option<Compression>,",
        "    pub chroma: Option<Chroma>,",
        "    pub components: &'static [Component],",
        "    pub planes: &'static [Plane],",
        "}",
        "",
        "/// One component, in the order vk.xml lists them: a packed format's from",
        "/// the most significant bits down, any other's in memory order. `bits` is",
        "/// `None` for a compressed format; `plane` is the plane that holds it in",
        "/// a multi-planar format.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct Component {",
        "    pub name: ComponentName,",
        "    pub bits: Option<u8>,",
        "    pub numeric_format: NumericFormat,",
        "    pub plane: Option<u8>,",
        "}",
        "",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub enum ComponentName {",
        *[f"    {c}," for c in COMPONENTS],
        "}",
        "",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub enum NumericFormat {",
        *[f"    {v}," for v in NUMERIC_FORMATS.values()],
        "}",
        "",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub enum Compression {",
        *[f"    {v}," for v in COMPRESSIONS.values()],
        "}",
        "",
        "/// Chroma subsampling: 4:2:0, 4:2:2 or 4:4:4.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub enum Chroma {",
        *[f"    C{c}," for c in CHROMAS],
        "}",
        "",
        "/// A plane of a multi-planar format: its extent is the image's divided",
        "/// by the divisors, and its texels are laid out as `compatible`'s.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct Plane {",
        "    pub index: u8,",
        "    pub width_divisor: u8,",
        "    pub height_divisor: u8,",
        "    pub compatible: VkFormat,",
        "}",
        "",
        "pub const FORMATS: &[FormatDesc] = &[",
        *[f"    {r}" for _, r in rows],
        "];",
        "",
        "pub fn format_desc(f: VkFormat) -> Option<&'static FormatDesc> {",
        "    FORMATS",
        "        .binary_search_by_key(&f, |d| d.format)",
        "        .ok()",
        "        .map(|i| &FORMATS[i])",
        "}",
        "",
    ]


def probe_layouts(include: pathlib.Path, probes: list[str]) -> list[str]:
    src = "\n".join(
        [
            "#include <stddef.h>",
            "#include <stdio.h>",
            "#include <vulkan/vulkan_core.h>",
            # A window system's types reach the probe by pointer only.
            "struct wl_display;",
            "struct wl_surface;",
            "#include <vulkan/vulkan_wayland.h>",
            "int main(void) {",
            *probes,
            "    return 0;",
            "}",
        ]
    )
    with tempfile.TemporaryDirectory(prefix="stel-vk-") as tmp:
        c = pathlib.Path(tmp) / "probe.c"
        exe = pathlib.Path(tmp) / "probe"
        c.write_text(src + "\n", encoding="utf-8")
        res = subprocess.run(
            ["cc", f"-I{include}", str(c), "-o", str(exe)], capture_output=True, text=True
        )
        if res.returncode != 0:
            raise SystemExit(f"layout probe failed to compile:\n{res.stderr}")
        run = subprocess.run([str(exe)], capture_output=True, text=True, check=True)
    lines = []
    for ln in run.stdout.splitlines():
        parts = ln.split()
        if parts[0] == "SIZE":
            lines.append(f"const _: () = assert!(size_of::<{parts[1]}>() == {parts[2]});")
        else:
            lines.append(
                f"const _: () = assert!(offset_of!({parts[1]}, {parts[2]}) == {parts[3]});"
            )
    return lines


def generate(headers: pathlib.Path, pin: dict, manifest: dict) -> str:
    root = ET.parse(headers / "registry" / "vk.xml").getroot()
    reg = Registry([root, ET.parse(headers / "registry" / "video.xml").getroot()])
    out = [
        "//! Vulkan types, enumerants and commands the driver uses, and every format.",
        "//!",
        f"//! Generated mechanically from Vulkan-Headers {pin['tag']} ({pin['commit']})",
        "//! `registry/vk.xml` and `registry/video.xml` by `tools/extract-vk/extract.py`;",
        "//! layouts are checked against the same pin's `vulkan_core.h` and",
        "//! `vulkan_wayland.h`.",
        "//!",
        "//! Upstream's copyright and license notice is in `NOTICE`.",
        "",
        "#![allow(non_camel_case_types, non_snake_case)]",
        "",
        "use core::ffi::{c_char, c_void};",
        "use core::mem::{offset_of, size_of};",
        "",
        "/// # Safety",
        "/// Every bit of `Self` may validly be zero.",
        "pub unsafe trait Zeroed: Copy {}",
        "",
        "pub fn zeroed<T: Zeroed>() -> T {",
        "    // SAFETY: `T: Zeroed` guarantees all-zero is a valid bit pattern.",
        "    unsafe { core::mem::zeroed() }",
        "}",
        "",
        "// SAFETY: all-zero is valid for primitive scalars, raw pointers, and arrays of `Zeroed`.",
        "unsafe impl Zeroed for u8 {}",
        "// SAFETY: primitive scalar.",
        "unsafe impl Zeroed for u16 {}",
        "// SAFETY: primitive scalar.",
        "unsafe impl Zeroed for u32 {}",
        "// SAFETY: primitive scalar.",
        "unsafe impl Zeroed for u64 {}",
        "// SAFETY: primitive scalar.",
        "unsafe impl Zeroed for i8 {}",
        "// SAFETY: primitive scalar.",
        "unsafe impl Zeroed for i16 {}",
        "// SAFETY: primitive scalar.",
        "unsafe impl Zeroed for i32 {}",
        "// SAFETY: primitive scalar.",
        "unsafe impl Zeroed for i64 {}",
        "// SAFETY: primitive scalar.",
        "unsafe impl Zeroed for usize {}",
        "// SAFETY: primitive scalar.",
        "unsafe impl Zeroed for f32 {}",
        "// SAFETY: primitive scalar.",
        "unsafe impl Zeroed for f64 {}",
        "// SAFETY: null is valid for raw pointers.",
        "unsafe impl<T: ?Sized> Zeroed for *const T {}",
        "// SAFETY: null is valid for raw pointers.",
        "unsafe impl<T: ?Sized> Zeroed for *mut T {}",
        "// SAFETY: an array of all-zero `Zeroed` elements is valid.",
        "unsafe impl<T: Zeroed, const N: usize> Zeroed for [T; N] {}",
        "",
    ]
    for name in manifest["constants"]:
        c_ty, v = reg.consts[name]
        ty = C_TYPES[c_ty]
        v = v.strip("()").rstrip("LUF")
        v = f"!{v[1:].rstrip('LUF')}" if v.startswith("~") else v
        out.append(f"pub const {name}: {ty} = {v};")
    for name in manifest.get("extension_constants", []):
        v = reg.ext_consts[name]
        # A video standard's version names a define of the version macro.
        made = reg.types.get(v)
        if made is not None:
            version = re.search(
                r"VK_MAKE_VIDEO_STD_VERSION\((\d+), *(\d+), *(\d+)\)", "".join(made.itertext())
            )
            major, minor, patch = (int(n) for n in version.groups())
            v = str(major << 22 | minor << 12 | patch)
        if v.startswith('"'):
            out.append(f"pub const {name}: &core::ffi::CStr = c{v};")
        else:
            out.append(f"pub const {name}: u32 = {v};")
    out.append("")
    probes: list[str] = []
    for name in manifest["types"]:
        emit_type(reg, name, out, probes)
    out.append("")
    for name in manifest["enumerants"]:
        real = reg.resolve(name)
        if real not in reg.enumerants:
            raise SystemExit(f"enumerant {name} not in vk.xml")
        parent = reg.parent[real]
        if parent not in manifest["types"]:
            raise SystemExit(f"enumerant {name} needs its type {parent} in the manifest")
        out.append(f"pub const {name}: {parent} = {reg.enumerants[real]};")
    out.append("")
    for name in manifest["commands"]:
        emit_command(reg, name, out)
    out.append("")
    emit_features(reg, root, emit_requires(reg, root, manifest, out), out)
    emit_formats(reg, root, out)
    out += probe_layouts(headers / "include", probes)
    return "\n".join(out) + "\n"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--headers", type=pathlib.Path, required=True, help="the pinned Vulkan-Headers tree"
    )
    ap.add_argument(
        "--check", action="store_true", help="verify the output matches the file on disk"
    )
    args = ap.parse_args()

    tool = pathlib.Path(__file__).resolve().parent
    pin = tomllib.loads((tool / "pin.toml").read_text(encoding="utf-8"))
    manifest = json.loads((tool / "manifest.json").read_text(encoding="utf-8"))
    out_path = tool.parent.parent / manifest["output"]
    content = generate(args.headers, pin, manifest)
    if args.check:
        if not out_path.exists() or out_path.read_text(encoding="utf-8") != content:
            print(f"out of date: {manifest['output']}", file=sys.stderr)
            return 1
        print(f"verified {manifest['output']}")
        return 0
    out_path.write_text(content, encoding="utf-8")
    print(f"wrote {manifest['output']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
