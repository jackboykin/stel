#!/usr/bin/env python3
"""Extract AMD's gfx12 tables as shipped in a pinned mesa into plain Rust, for
the hand-kept names in manifest.json:

- PM4 packet fields from the PM4 table, as `(dword, shift, mask)`, the dword
  counted from the packet header (0);
- resource descriptor sizes (dwords), fields as `(shift, mask)` within their
  dword, and enumerant values, from the resource register database;
- surface layouts for hand-kept cases, as mesa's own addrlib computes them
  (`addrlib_probe.cpp`, compiled against the pinned addrlib);
- the gfx12 queue preamble as mesa's own functions emit it for given card
  inputs (`preamble_probe.c`, with the functions' text pasted in), and the
  ring sizing constants they rest on;
- for the same Vulkan formats, what radv's own format support says on gfx12
  (`formats_probe.c`, with radv's and mesa's functions pasted in): format
  features, colour-buffer encoding and depth format;
- for hand-kept Vulkan formats, what mesa knows of each: its gallium format
  (`vk_format.c`), block and swizzle (`u_format.yaml`), and image format as
  mesa's own `gfx10_format_table.py` maps it.

mesa's format parser reads YAML; PyYAML does the reading (through
`uv run --with pyyaml` when python lacks it) and mesa's parser gets the
result.
"""

import argparse
import concurrent.futures
import functools
import importlib.util
import json
import pathlib
import re
import subprocess
import sys
import tempfile
import tomllib
import types


def find(o, name):
    if isinstance(o, dict):
        for k, v in o.items():
            if k == name:
                return v
            r = find(v, name)
            if r is not None:
                return r
    return None


def field(packets, engine, packet, name):
    pkt = find(packets[engine], packet)
    if pkt is None:
        raise SystemExit(f"{engine} {packet} not in the table")
    for word, alts in pkt["word"].items():
        for alt in alts.values():
            if name in alt:
                bits = alt[name]["bits_str"]
                hi, lo = (bits.split(":") + [bits])[:2]
                hi, lo = int(hi), int(lo)
                mask = ((1 << (hi - lo + 1)) - 1) << lo
                return int(word) - 1, lo, mask
    raise SystemExit(f"{engine} {packet}.{name} not in the table")


def mask_of(lo, hi):
    return ((1 << (hi - lo + 1)) - 1) << lo


def rsrc(db, out, entry):
    for name in entry.get("descriptors", []):
        words = [m for m in db["register_mappings"] if m["name"].startswith(name + "_WORD")]
        if not words:
            raise SystemExit(f"{name} not in the database")
        out.append(f"pub const {name}_DWORDS: usize = {len(words)};")
    for reg, name in entry.get("rsrc_fields", []):
        fields = db["register_types"].get(reg, {}).get("fields", [])
        f = next((f for f in fields if f["name"] == name), None)
        if f is None:
            raise SystemExit(f"{reg}.{name} not in the database")
        lo, hi = f["bits"]
        out.append(f"pub const {reg}_{name}: (u32, u32) = ({lo}, 0x{mask_of(lo, hi):08x});")
    for enum, name in entry.get("rsrc_enums", []):
        e = next((e for e in db["enums"][enum]["entries"] if e["name"] == name), None)
        if e is None:
            raise SystemExit(f"{enum}.{name} not in the database")
        ident = f"E_{name}" if name[0].isdigit() else name
        out.append(f"pub const {ident}: u32 = {e['value']};")


def c_enum(mesa, header, name):
    text = (mesa / header).read_text()
    m = re.search(rf"\b{name}\s*=\s*(0x[0-9a-fA-F]+|\d+)\s*,", text)
    if not m:
        raise SystemExit(f"{name} has no explicit value in {header}")
    return int(m.group(1), 0)


def texels_of(seed, w, h, layers, levels, volume, samples):
    """Texels to ask addrlib the place of: of each level the first and the
    last, and a few between that the case's number picks."""
    state = seed * 0x9E3779B97F4A7C15 + 1

    def below(n):
        nonlocal state
        state = (state * 6364136223846793005 + 1442695040888963407) % (1 << 64)
        return (state >> 33) % n

    texels = []
    for level in range(levels):
        lw, lh = max(1, w >> level), max(1, h >> level)
        slices = max(1, layers >> level) if volume else layers
        texels.append((level, 0, 0, 0, 0))
        texels.append((level, slices - 1, lw - 1, lh - 1, samples - 1))
        for _ in range(4):
            texels.append((level, below(slices), below(lw), below(lh), below(samples)))
    return texels


def addrlib_cases(mesa, tool, spec, out):
    lib = mesa / "src/amd/addrlib"
    sources = sorted(str(f) for f in (lib / "src").rglob("*.cpp"))
    incs = [lib / "inc", lib / "src", lib / "src/core"] + sorted((lib / "src/chip").iterdir())
    header = "src/amd/addrlib/inc/addrtypes.h"
    lines = []
    asked = []
    holds = {"colour": 0, "depth": 1, "stencil": 2}
    for n, case in enumerate(spec["cases"]):
        # A case is a 2d single-sample colour surface unless it says more.
        mode, bpe, w, h, layers, levels, rsrc, samples, what = (
            case + ["ADDR_RSRC_TEX_2D", 1, "colour"][len(case) - 6 :]
        )
        texels = texels_of(n, w, h, layers, levels, rsrc == "ADDR_RSRC_TEX_3D", samples)
        asked.append(texels)
        lines.append(
            f"{c_enum(mesa, header, mode)} {bpe} {w} {h} {layers} {levels} "
            f"{c_enum(mesa, header, rsrc)} {samples} {holds[what]} {len(texels)} "
            + " ".join(" ".join(map(str, t)) for t in texels)
        )
    with tempfile.TemporaryDirectory(prefix="stel-addrlib-") as tmp:
        exe = pathlib.Path(tmp) / "probe"
        cmd = [
            "c++",
            "-std=c++17",
            "-O1",
            "-w",
            "-DADDR_FASTCALL=",
            "-DLITTLEENDIAN_CPU",
            *[f"-I{i}" for i in incs],
            *sources,
            str(tool / spec["probe"]),
            "-o",
            str(exe),
        ]
        subprocess.run(cmd, check=True)
        res = subprocess.run(
            [str(exe)], input="\n".join(lines) + "\n", capture_output=True, text=True, check=True
        )
    out += [
        "/// One surface as addrlib lays it out: the inputs, then the surface's",
        "/// bytes, one layer's bytes, alignment and first level in the mip tail,",
        "/// and each level's (offset in the layer, pitch, height), in elements.",
        "pub struct Case {",
        "    pub swizzle: u32,",
        "    pub bpe: u32,",
        "    pub width: u32,",
        "    pub height: u32,",
        "    /// Layers, or a 3d surface's depth.",
        "    pub layers: u32,",
        "    pub levels: u32,",
        "    /// addrlib's resource type.",
        "    pub resource: u32,",
        "    pub samples: u32,",
        "    /// 0 colour, 1 depth, 2 stencil.",
        "    pub holds: u32,",
        "    pub bytes: u64,",
        "    pub slice: u64,",
        "    pub align: u64,",
        "    pub first_in_tail: u32,",
        "    pub mips: &'static [(u64, u32, u32)],",
        "    /// Texels of it: level, slice, x, y and sample, and the byte of",
        "    /// the surface each begins at.",
        "    pub texels: &'static [(u32, u32, u32, u32, u32, u64)],",
        "}",
        "",
        "pub const CASES: &[Case] = &[",
    ]
    for ln, texels in zip(res.stdout.splitlines(), asked, strict=True):
        v = [int(x) for x in ln.split()]
        at = v[len(v) - len(texels) :]
        v = v[: len(v) - len(texels)]
        mips = ", ".join(f"({v[i]}, {v[i + 1]}, {v[i + 2]})" for i in range(13, len(v), 3))
        if -1 in at:
            raise SystemExit(f"addrlib places no texel {texels[at.index(-1)]} of case {v[:9]}")
        places = ", ".join(str((*t, a)) for t, a in zip(texels, at))
        out.append(
            f"    Case {{ swizzle: {v[0]}, bpe: {v[1]}, width: {v[2]}, height: {v[3]}, "
            f"layers: {v[4]}, levels: {v[5]}, resource: {v[6]}, samples: {v[7]}, holds: {v[8]}, "
            f"bytes: {v[9]}, slice: {v[10]}, align: {v[11]}, first_in_tail: {v[12]}, "
            f"mips: &[{mips}], texels: &[{places}] }},"
        )
    out.append("];")


def c_function(text, name):
    """A C function definition's text, from its return type to its closing
    brace at the start of a line."""
    m = re.search(rf"^\w[\w ]*\s\**{name}\([^;{{]*\)\s*\{{", text, re.M)
    if not m:
        raise SystemExit(f"{name} not found")
    return text[m.start() : text.index("\n}\n", m.start()) + 3]


def ring_constants(mesa):
    """ac_gpu_info.c's gfx12 ring sizing: attribute ring bytes per shader
    engine, and the position and primitive exports the other two rings hold."""
    text = (mesa / "src/amd/common/ac_gpu_info.c").read_text()
    at = text.index("if (info->gfx_level >= GFX12) {", text.index("num_prim_exports = 0"))
    branch = text[at : text.index("} else", at)]
    attr = re.search(r"attribute_ring_size_per_se = (\d+) \* 1024;", branch)
    prim = re.search(r"num_prim_exports = (\d+);", branch)
    pos = re.search(r"num_pos_exports = (\d+);", branch)
    if not (attr and prim and pos):
        raise SystemExit("gfx12 ring sizes not found in ac_gpu_info.c")
    return int(attr.group(1)) * 1024, int(pos.group(1)), int(prim.group(1))


def gen_amd_headers(mesa, tmp):
    """The register and packet headers mesa's build generates
    (src/amd/common/meson.build), generated the same way into `tmp`."""
    for name, text in amd_headers(mesa).items():
        (tmp / name).write_text(text)


@functools.cache
def amd_headers(mesa):
    """Each header `gen_amd_headers` writes, by name."""
    regs = mesa / "src/amd/registers"
    packets = mesa / "src/amd/packets"
    reg_files = [
        regs / f"{n}.json"
        for n in (
            "gfx6",
            "gfx7",
            "gfx8",
            "gfx81",
            "gfx9",
            "gfx940",
            "gfx10",
            "gfx103",
            "gfx11",
            "gfx115",
            "gfx12",
            "pkt3",
            "gfx10-rsrc",
            "gfx11-rsrc",
            "gfx12-rsrc",
            "registers-manually-defined",
        )
    ]
    packet_files = [
        packets / "cp_pm4_table_data_gfx11.json",
        packets / "pm4_it_opcodes_gfx11.h",
        packets / "cp_pm4_table_data_gfx12.json",
        packets / "pm4_it_opcodes_gfx12.h",
    ]

    headers = {}

    def gen(name, cmd):
        headers[name] = subprocess.run(
            [sys.executable, "-B", *map(str, cmd)], capture_output=True, text=True, check=True
        ).stdout

    gen(
        "amdgfxregs.h",
        [regs / "makeregheader.py", *reg_files, "--sort", "address", "--guard", "AMDGFXREGS_H"],
    )
    for g in ("gfx11", "gfx12"):
        gen(
            f"amd_cp_packets_{g}.h",
            [packets / "parse_cp_pm4_table_data_json.py", *packet_files, g, "packets_h"],
        )
    return headers


def preamble(mesa, tool, spec, out):
    common = mesa / "src/amd/common"
    attr, pos, prim = ring_constants(mesa)
    out += [
        "/// mesa's gfx12 ring sizing (`ac_gpu_info.c`): attribute ring bytes per",
        "/// shader engine before 64 KiB alignment, and the position and primitive",
        "/// exports one shader engine's share of the other two rings holds.",
        f"pub const ATTRIBUTE_RING_BYTES_PER_SE: u32 = {attr};",
        f"pub const POS_RING_EXPORTS: u32 = {pos};",
        f"pub const PRIM_RING_EXPORTS: u32 = {prim};",
        "",
    ]
    cmdbuf = (common / "ac_cmdbuf.c").read_text()
    queue = source(mesa, "src/amd/vulkan/radv_queue.c")
    bodies = "\n".join(
        [
            c_function((common / "ac_shader_util.c").read_text(), "ac_apply_cu_en"),
            c_function(cmdbuf, "gfx12_init_compute_preamble_state"),
            c_function(cmdbuf, "gfx12_init_graphics_preamble_state"),
            c_function((common / "ac_cmdbuf_cp.c").read_text(), "ac_emit_cp_gfx11_ge_rings"),
            c_function(queue, "radv_pack_float_12p4"),
            c_function(queue, "radv_emit_compute"),
            c_function(queue, "radv_emit_graphics"),
        ]
    )
    regs = mesa / "src/amd/registers"
    se, rbs, ring_va = spec["shader_engines"], spec["render_backends"], spec["ring_va"]
    with tempfile.TemporaryDirectory(prefix="stel-preamble-") as tmp:
        tmp = pathlib.Path(tmp)
        gen_amd_headers(mesa, tmp)
        (tmp / "bodies.c").write_text(bodies)
        exe = tmp / "probe"
        subprocess.run(
            [
                "cc",
                "-std=gnu11",
                "-O1",
                "-w",
                f"-I{tmp}",
                f"-I{common}",
                str(tool / spec["probe"]),
                "-o",
                str(exe),
            ],
            check=True,
        )
        res = subprocess.run(
            [str(exe), str(se), str(rbs), str(ring_va), str(attr), str(pos), str(prim)],
            capture_output=True,
            text=True,
            check=True,
        )
    db = json.loads((regs / "gfx12.json").read_text())
    name = {
        m["map"]["at"]: m["name"]
        for m in db["register_mappings"]
        if m["map"].get("to") == "mm" and "gfx12" in m.get("chips", ["gfx12"])
    }
    omit = {
        m["map"]["at"]: n for n in spec["omit"] for m in db["register_mappings"] if m["name"] == n
    }
    if len(omit) != len(spec["omit"]):
        raise SystemExit("an omitted register is not in the database")
    misplaced = spec["misplaced"]["bytes"]
    parts, seen = {}, set()
    for ln in res.stdout.splitlines():
        kind, *v = ln.split()
        if kind == "part":
            cur = parts.setdefault(v[0], {"reg": {}, "regindex": {}, "dw": []})
        elif kind == "dw":
            cur["dw"].append(int(v[0]))
        elif int(v[0]) in omit:
            seen.add(int(v[0]))
        elif misplaced[0] <= int(v[0]) < misplaced[1]:
            continue
        elif int(v[0]) not in name:
            raise SystemExit(f"the preamble writes 0x{int(v[0]):x}, no gfx12 register")
        else:
            # A register written twice keeps its last value.
            cur[kind].pop(int(v[0]), None)
            cur[kind][int(v[0])] = [int(x) for x in v[1:]]
    if seen != set(omit):
        raise SystemExit("an omitted register is not written by the preamble")
    out += [
        f"/// The inputs mesa's preamble was run with: navi 48's {se} shader engines",
        f"/// and {rbs} render backends, the rings at this address, no border colour",
        "/// table, and every compute unit enabled.",
        f"pub const SHADER_ENGINES: u32 = {se};",
        f"pub const RENDER_BACKENDS: u32 = {rbs};",
        f"pub const RING_VA: u64 = 0x{ring_va:x};",
        "",
        "/// What one part of the preamble writes: registers as (name, byte offset",
        "/// in the register space, value), the last write of each; registers",
        "/// written with `SET_SH_REG_INDEX` as (name, byte offset, value, index);",
        "/// and the dwords written outside register writes. Left out, because the",
        "/// dispatch and draw paths write them with each shader's address: "
        + ", ".join(f"`{n}`" for n in spec["omit"])
        + ".",
        "/// Also left out: " + spec["misplaced"]["why"],
        "pub struct Part {",
        "    pub regs: &'static [(&'static str, u32, u32)],",
        "    pub indexed: &'static [(&'static str, u32, u32, u32)],",
        "    pub dwords: &'static [u32],",
        "}",
    ]
    for part, w in parts.items():
        out.append(f"pub const {part.upper()}: Part = Part {{")
        out.append("    regs: &[")
        out += [f'        ("{name[r]}", 0x{r:05x}, 0x{v[0]:08x}),' for r, v in w["reg"].items()]
        out.append("    ],")
        out.append("    indexed: &[")
        out += [
            f'        ("{name[r]}", 0x{r:05x}, 0x{v[0]:08x}, {v[1]}),'
            for r, v in w["regindex"].items()
        ]
        out.append("    ],")
        out.append("    dwords: &[" + ", ".join(f"0x{d:08x}" for d in w["dw"]) + "],")
        out.append("};")


def span(text, start, last):
    """C text from `start` to the end of the function whose head is `last`."""
    a = text.index(start)
    b = text.index("\n}\n", text.index(last, a)) + 3
    return text[a:b]


def python_with_yaml():
    """A python that has PyYAML, asked in a fresh process: `formats` puts a
    stand-in yaml module in this one."""
    if subprocess.run([sys.executable, "-c", "import yaml"], capture_output=True).returncode == 0:
        return [sys.executable, "-B"]
    return ["uv", "run", "--quiet", "--no-project", "--with", "pyyaml", "python3", "-B"]


def format_caps(mesa, tool, spec, out):
    """radv's gfx12 format support for the formats `format_defs.rs` lists,
    run as mesa runs it."""
    manifest = json.loads((tool / "manifest.json").read_text())
    asked = next(e for e in manifest["files"] if e["output"] == spec["formats_of"])
    names = asked["formats"]["vk_formats"]
    common = mesa / "src/amd/common"
    with tempfile.TemporaryDirectory(prefix="stel-format-caps-") as tmp:
        tmp = pathlib.Path(tmp)
        tree = tmp / "mesa"
        tree.mkdir()
        take(
            mesa,
            tree,
            "src/util",
            "include",
            "src/vulkan/util",
            "src/c11",
            "src/compiler/shader_enums.h",
        )
        fmt = tree / "src/util/format"
        # The format headers and table mesa's build generates
        # (src/util/format/meson.build), generated the same way.
        for flag, name in (
            ("--enums", "u_format_gen.h"),
            ("--header", "u_format_pack.h"),
            (None, "u_format_table.c"),
        ):
            cmd = [*python_with_yaml(), "u_format_table.py", "u_format.yaml"]
            (fmt / name).write_text(
                subprocess.run(
                    cmd + ([flag] if flag else []),
                    cwd=fmt,
                    capture_output=True,
                    text=True,
                    check=True,
                ).stdout
            )
        gen_amd_headers(mesa, tmp)
        (tmp / "radv_formats.h").write_text(source(mesa, "src/amd/vulkan/radv_formats.h"))
        table = (fmt / "u_format_table.c").read_text()
        uformat = (fmt / "u_format.c").read_text()
        vkf = (tree / "src/vulkan/util/vk_format.c").read_text()
        vku = (tree / "src/vulkan/util/vk_util.h").read_text()
        radv = source(mesa, "src/amd/vulkan/radv_formats.c")
        at = vku.index("#define VK_EXT_OFFSET")
        bodies = "\n".join(
            [
                span(
                    table,
                    "static const struct util_format_description\nutil_format_descriptions",
                    "util_format_description(enum pipe_format format)\n{",
                ),
                *[
                    c_function(uformat, n)
                    for n in (
                        "util_format_is_luminance",
                        "util_format_is_luminance_alpha",
                        "util_format_is_intensity",
                        "util_format_is_pure_integer",
                    )
                ],
                vku[at : vku.index("\nstatic inline", at)],
                span(
                    vkf,
                    "const enum pipe_format vk_format_map[]",
                    "vk_format_to_pipe_format(VkFormat vkformat)\n{",
                ),
                c_function(vkf, "vk_format_aspects"),
                span(
                    vkf, "#define fmt_unsupported", "vk_format_get_ycbcr_info(VkFormat format)\n{"
                ),
                '#include "ac_formats.c"\n',
                span(
                    radv,
                    "uint32_t\nradv_translate_buffer_numformat",
                    "radv_physical_device_get_format_properties(struct",
                ),
            ]
        )
        (tmp / "bodies.c").write_text(bodies)
        (tmp / "asked.h").write_text("#define ASKED " + " ".join(f"X({n})" for n in names) + "\n")
        exe = tmp / "probe"
        subprocess.run(
            [
                "cc",
                "-std=gnu11",
                "-O1",
                "-w",
                "-DUTIL_ARCH_LITTLE_ENDIAN=1",
                "-DUTIL_ARCH_BIG_ENDIAN=0",
                "-DHAVE_PTHREAD",
                "-DHAVE_STRUCT_TIMESPEC",
                "-DHAVE_TIMESPEC_GET",
                f"-I{tmp}",
                f"-I{tree / 'src'}",
                f"-I{tree / 'include'}",
                f"-I{fmt}",
                f"-I{tree / 'src/vulkan/util'}",
                f"-I{common}",
                str(tool / spec["probe"]),
                "-o",
                str(exe),
            ],
            check=True,
        )
        res = subprocess.run([str(exe)], capture_output=True, text=True, check=True)
    out += [
        "use super::vk_defs;",
        "",
        "/// What radv's own code says of a format on gfx12 (navi 48), as it runs",
        "/// with no separate compute or transfer queue, no host image copy, no",
        "/// acceleration structures, no video and no compression emulation (each",
        "/// of those only adds extension bits).",
        "///",
        "/// The features are `VkFormatFeatureFlags2`, all radv sets: below bit 32",
        "/// they are `VkFormatFeatureFlagBits` and include bits of extensions and",
        "/// of later core versions (minmax filtering, bit 16; storage without",
        "/// format, bits 31 and 32; depth comparison, bit 33; shading-rate",
        "/// attachment, bit 30; indirect image copy, bit 59), so what is",
        "/// advertised is masked by the reader. A depth format radv refuses",
        "/// (`VK_FORMAT_D24_UNORM_S8_UINT`) still has its `depth` format; its",
        "/// features say it is refused.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct Caps {",
        "    pub linear: u64,",
        "    pub optimal: u64,",
        "    pub buffer: u64,",
        "    /// How a colour target holds it, when it can be one.",
        "    pub color: Option<Color>,",
        "    /// `DB_Z_INFO.FORMAT` (`ac_translate_dbformat`), when it has depth.",
        "    pub depth: Option<u32>,",
        "    pub stencil: bool,",
        "}",
        "",
        "/// A colour target's encoding: `CB_COLOR0_INFO`'s format",
        "/// (`ac_get_cb_format`), number type (`ac_get_cb_number_type`) and swap",
        "/// (`ac_translate_colorswap`), and whether radv lets it blend.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct Color {",
        "    pub format: u32,",
        "    pub number: u32,",
        "    pub swap: u32,",
        "    pub blend: bool,",
        "}",
        "",
        "pub fn caps(f: vk_defs::VkFormat) -> Option<Caps> {",
        "    Some(match f {",
    ]
    lines = res.stdout.splitlines()
    if [ln.split()[0] for ln in lines] != names:
        raise SystemExit("the format probe did not answer every format")
    for ln in lines:
        vk, lin, opt, buf, cb, num, swap, blend, db, stencil = ln.split()
        color = (
            "None"
            if cb == "-1"
            else f"Some(Color {{ format: {cb}, number: {num}, swap: {swap}, "
            f"blend: {'true' if blend == '1' else 'false'} }})"
        )
        depth = "None" if db == "-1" else f"Some({db})"
        out.append(
            f"        vk_defs::{vk} => Caps {{ linear: 0x{int(lin):016x}, optimal: 0x{int(opt):016x}, "
            f"buffer: 0x{int(buf):016x}, color: {color}, depth: {depth}, "
            f"stencil: {'true' if stencil == '1' else 'false'} }},"
        )
    out += ["        _ => return None,", "    })", "}"]


def vk_enum(header, ty):
    """The core enumerants of a C enum in vulkan_core.h, in order: no
    extension values (1000000000 and up), no aliases, no _MAX_ENUM."""
    m = re.search(rf"typedef enum {ty} {{(.*?)}} {ty};", header, re.S)
    if not m:
        raise SystemExit(f"{ty} not found in vulkan_core.h")
    names = []
    for name, value in re.findall(r"^\s*(VK_\w+) = (-?\w+),?$", m.group(1), re.M):
        if (
            not name.endswith("_MAX_ENUM")
            and re.fullmatch(r"-?(0x[0-9A-Fa-f]+|\d+)", value)
            and int(value, 0) < 1000000000
        ):
            names.append(name)
    return names


def state(mesa, tool, spec, out):
    """radv's translations of draw state into gfx12 register values, its
    blend equations over every core factor and operation, its constants and
    gfx12 image limits, all as radv's own code gives them."""
    with tempfile.TemporaryDirectory(prefix="stel-state-") as tmp:
        tmp = pathlib.Path(tmp)
        take(mesa, tmp, "include")
        header = (tmp / "include/vulkan/vulkan_core.h").read_text()
        gen_amd_headers(mesa, tmp)
        (tmp / "radv_constants.h").write_text(source(mesa, "src/amd/vulkan/radv_constants.h"))
        graphics = source(mesa, "src/amd/vulkan/radv_pipeline_graphics.h")
        cmd = source(mesa, "src/amd/vulkan/radv_cmd_buffer.c")
        pipeline = source(mesa, "src/amd/vulkan/radv_pipeline_graphics.c")
        physical = source(mesa, "src/amd/vulkan/radv_physical_device.c")
        (tmp / "bodies.c").write_text(
            "\n".join(
                [
                    *[
                        c_function(graphics, n)
                        for n in (
                            "radv_translate_prim",
                            "radv_translate_fill",
                            "radv_translate_stencil_op",
                            "radv_translate_blend_logic_op",
                            "radv_translate_blend_function",
                            "radv_translate_blend_factor",
                            "radv_translate_blend_opt_factor",
                            "radv_translate_blend_opt_function",
                            "radv_blend_factor_uses_dst",
                            "radv_normalize_blend_factor",
                        )
                    ],
                    c_function(cmd, "vk_to_index_type"),
                    c_function(cmd, "radv_get_primitive_restart_index"),
                    c_function(pipeline, "radv_blend_remove_dst"),
                    c_function(pipeline, "radv_translate_blend_equation"),
                    c_function(physical, "radv_init_image_properties"),
                ]
            )
        )
        enums = {t: vk_enum(header, t) for _, t, _ in spec["translations"]}
        lines = ['#include "radv_constants.h"', "static void translations(void)", "{"]
        for name, ty, call in spec["translations"]:
            for vk in enums[ty]:
                lines.append(f'   printf("map {name} {vk} %u\\n", (unsigned)({call.format(vk)}));')
        for c in spec["constants"]:
            lines.append(f'   printf("const {c} %u\\n", (unsigned)({c}));')
        lines.append("}")
        # radv's limits, each its initializer's expression as radv writes
        # it, evaluated by the probe; `max_viewport_size` is radv's local.
        size = re.search(r"^\s*(const int32_t max_viewport_size = [^;]*;)", physical, re.M)
        lines += [
            "static void limits(struct radv_physical_device *pdev)",
            "{",
            "   " + size.group(1),
        ]
        for field, ty in spec["limits"]:
            m = re.search(rf"^\s*\.{field} = (.*),$", physical, re.M)
            if not m:
                raise SystemExit(f"radv sets no {field}")
            expr = m.group(1)
            parts = (
                [x.strip() for x in expr.strip("{}").split(",")] if expr.startswith("{") else [expr]
            )
            fmt = " ".join(["%.17g"] * len(parts))
            vals = ", ".join(f"(double)({x})" for x in parts)
            lines.append(f'   printf("limit {field} {fmt}\\n", {vals});')
        lines.append("}")
        lines.append("#define FACTORS " + ", ".join(enums["VkBlendFactor"]))
        lines.append("#define OPS " + ", ".join(enums["VkBlendOp"]))
        (tmp / "asked.h").write_text("\n".join(lines) + "\n")
        exe = tmp / "probe"
        subprocess.run(
            [
                "cc",
                "-std=gnu11",
                "-O1",
                "-w",
                f"-I{tmp}",
                f"-I{tmp / 'include'}",
                f"-I{mesa / 'src/amd/common'}",
                str(tool / spec["probe"]),
                "-o",
                str(exe),
            ],
            check=True,
        )
        res = subprocess.run([str(exe)], capture_output=True, text=True, check=True)
    maps, consts, blend, limits = {}, [], {"same": [], "alpha": []}, {}
    image = None
    for ln in res.stdout.splitlines():
        kind, *v = ln.split()
        if kind == "map":
            maps.setdefault(v[0], []).append((v[1], int(v[2])))
        elif kind == "const":
            consts.append((v[0], int(v[1])))
        elif kind == "blend":
            blend[v[0]].append(int(v[1]))
        elif kind == "image":
            image = [int(x) for x in v]
        elif kind == "limit":
            limits[v[0]] = [float(x) for x in v[1:]]
    out += ["use super::vk_defs;", ""]
    for name, ty, call in spec["translations"]:
        fn = call.split("(")[0]
        out += [
            f"/// `{fn}` on gfx12, for every core `{ty}`.",
            f"pub fn {name}(v: vk_defs::{ty}) -> Option<u32> {{",
            "    Some(match v {",
        ]
        out += [f"        vk_defs::{vk} => 0x{val:x}," for vk, val in maps[name]]
        out += ["        _ => return None,", "    })", "}", ""]
    out.append("/// radv's limits (`radv_constants.h`).")
    out += [f"pub const {c}: u32 = {v};" for c, v in consts]
    out += [
        "",
        "/// radv's gfx12 image limits (`radv_init_image_properties`).",
        f"pub const IMAGE_MAX_WIDTH: u32 = {image[0]};",
        f"pub const IMAGE_MAX_HEIGHT: u32 = {image[1]};",
        f"pub const IMAGE_MAX_DEPTH: u32 = {image[2]};",
        f"pub const IMAGE_MAX_ARRAY_LAYERS: u32 = {image[3]};",
        "",
        "/// radv's gfx12 limits, as `radv_get_physical_device_properties` sets",
        "/// them (its expressions evaluated by the probe).",
        "pub fn radv_limits(l: &mut vk_defs::VkPhysicalDeviceLimits) {",
    ]
    for field, ty in spec["limits"]:
        vals = limits[field]
        lit = [f"{v!r}" if ty == "f32" else str(int(v)) for v in vals]
        if not all(ty == "f32" or v == int(v) for v in vals):
            raise SystemExit(f"{field} is not whole")
        out.append(
            f"    l.{field} = " + (lit[0] if len(lit) == 1 else "[" + ", ".join(lit) + "]") + ";"
        )
    out += [
        "}",
        "",
        "/// The core blend factors and operations, in the order of the blend",
        "/// cases below.",
        f"pub const BLEND_FACTORS: [vk_defs::VkBlendFactor; {len(enums['VkBlendFactor'])}] = ["
        + ", ".join(f"vk_defs::{e}" for e in enums["VkBlendFactor"])
        + "];",
        f"pub const BLEND_OPS: [vk_defs::VkBlendOp; {len(enums['VkBlendOp'])}] = ["
        + ", ".join(f"vk_defs::{e}" for e in enums["VkBlendOp"])
        + "];",
        "",
        "/// `CB_BLEND0_CONTROL` as `radv_translate_blend_equation` gives it, for",
        "/// each (operation, source, destination) in the orders above: with alpha",
        "/// blended as colour (`SAME`), and with colour fixed at (add, one, zero)",
        "/// and alpha taking each (`ALPHA`).",
    ]
    for key in ("same", "alpha"):
        vals = blend[key]
        out.append(f"pub const BLEND_{key.upper()}: [u32; {len(vals)}] = [")
        out += [
            "    " + ", ".join(f"0x{v:08x}" for v in vals[i : i + 8]) + ","
            for i in range(0, len(vals), 8)
        ]
        out.append("];")


def source(mesa, path):
    return (mesa / path).read_text()


def take(mesa, to, *paths):
    """Copies of `paths` under `to`, writable where the pinned tree is not."""
    subprocess.run(
        ["cp", "-r", "--parents", "--no-preserve=mode", *paths, str(to)], cwd=mesa, check=True
    )


def load_yaml(text):
    """YAML read by PyYAML, as plain data."""
    code = "import json, sys, yaml; json.dump(yaml.safe_load(sys.stdin), sys.stdout)"
    if importlib.util.find_spec("yaml"):
        cmd = [sys.executable, "-c", code]
    else:
        cmd = ["uv", "run", "--quiet", "--no-project", "--with", "pyyaml", "python3", "-c", code]
    return json.loads(
        subprocess.run(cmd, input=text, capture_output=True, text=True, check=True).stdout
    )


NUMBERS = ("Unorm", "Snorm", "Uscaled", "Sscaled", "Uint", "Sint", "Float", "Padding")


def number(parse, c):
    """How a stored channel holds its number; Vulkan has no fixed-point one."""
    if c.type == parse.FIXED:
        raise SystemExit("a fixed-point channel, which no Vulkan format has")
    if c.type in (parse.UNSIGNED, parse.SIGNED):
        n = 0 if c.norm else 4 if c.pure else 2
        return NUMBERS[n + (c.type == parse.SIGNED)]
    return "Float" if c.type == parse.FLOAT else "Padding"


def formats(mesa, spec, out):
    """Each Vulkan format's description, by mesa's own scripts."""
    vk_map = dict(
        re.findall(
            r"\[(VK_FORMAT_\w+)\] = (PIPE_FORMAT_\w+),",
            source(mesa, "src/vulkan/util/vk_format.c"),
        )
    )
    with tempfile.TemporaryDirectory(prefix="stel-formats-") as tmp:
        tmp = pathlib.Path(tmp)
        (tmp / "u_format_parse.py").write_text(source(mesa, "src/util/format/u_format_parse.py"))
        (tmp / "u_format.yaml").write_text("")
        doc = load_yaml(source(mesa, "src/util/format/u_format.yaml"))
        yaml = types.ModuleType("yaml")
        yaml.load = lambda stream, Loader=None: doc
        yaml.SafeLoader = yaml.CSafeLoader = None
        sys.modules.setdefault("yaml", yaml)
        # The table script renders C through mako at the end; only its
        # mapping is wanted, so mako is a stand-in that renders nothing.
        mako = types.ModuleType("mako")
        mako.template = types.SimpleNamespace(Template=lambda *a, **k: None)
        sys.modules.setdefault("mako", mako)
        sys.modules.setdefault("mako.template", mako.template)
        sys.path[:0] = [str(tmp), str(mesa / "src/amd/registers"), str(mesa / "src/amd/common")]
        parse = importlib.import_module("u_format_parse")
        table = importlib.import_module("gfx10_format_table")
        regdb = importlib.import_module("regdb")
        pipe = parse.parse(str(tmp / "u_format.yaml"))
    db = regdb.RegisterDatabase.from_json(json.loads((mesa / spec["registers"]).read_text()))
    enum = db.enum("GFX11_FORMAT")
    hw = [table.Gfx10Format(e) for e in enum.entries]
    mapped = dict(table.pipe_formats_to_formats(pipe, table.Gfx10FormatMapping(pipe, hw)))
    value = {e.name[len("GFX11_FORMAT_") :]: e.value for e in enum.entries}
    # A little-endian alias names the same format (`u_format.h` on our hosts).
    by_name = {n: f for f in pipe for n in (f.name, f.le_alias) if n}
    used = {number(parse, c) for vk in spec["vk_formats"] for c in by_name[vk_map[vk]].le_channels}
    out += [
        "use super::vk_defs;",
        "",
        "/// A format as mesa describes it: the image format the texture unit",
        "/// reads it as, whether that holds only for buffers, the bytes and",
        "/// texels of one block, and where each of x, y, z and w comes from",
        "/// (0 to 3: a stored channel; 4: zero; 5: one; 6: none), and the",
        "/// stored channels from the texel's lowest bit up, each a number and",
        "/// its bits (a channel of 0 bits is not stored).",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct Format {",
        "    pub img: u32,",
        "    pub buffers_only: bool,",
        "    pub bytes: u32,",
        "    pub block: (u32, u32),",
        "    pub swizzle: [u8; 4],",
        "    pub srgb: bool,",
        "    pub depth_stencil: bool,",
        "    pub channels: [(Number, u8); 4],",
        "}",
        "",
        "/// How a stored channel holds its number: mesa's type, and whether it",
        "/// is normalized or pure (an integer read as one); padding holds none.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub enum Number {",
        *[f"    {n}," for n in NUMBERS if n in used],
        "}",
        "",
        "pub fn format(f: vk_defs::VkFormat) -> Option<Format> {",
        "    Some(match f {",
    ]
    for vk in spec["vk_formats"]:
        pf = by_name[vk_map[vk]]
        args = mapped.get(pf.name)
        if args is None:
            raise SystemExit(f"{vk} ({pf.name}) has no image format in mesa")
        img, *flags = [a.strip() for a in args.split(",")]
        swz = pf.le_swizzles
        out.append(
            f"        vk_defs::{vk} => Format {{ img: {value[img]}, "
            f"buffers_only: {'true' if any('buffers_only' in f for f in flags) else 'false'}, "
            f"bytes: {pf.block_size() // 8}, block: ({pf.block_width}, {pf.block_height}), "
            f"swizzle: [{', '.join(str(x) for x in swz)}], "
            f"srgb: {'true' if pf.colorspace == parse.SRGB else 'false'}, "
            f"depth_stencil: {'true' if pf.colorspace == parse.ZS else 'false'}, "
            f"channels: [{', '.join(f'(Number::{number(parse, c)}, {c.size})' for c in pf.le_channels)}] }},"
        )
    out += ["        _ => return None,", "    })", "}"]


def isa_gfx12(mesa, names, out):
    """GFX12 instruction opcodes from mesa's ACO opcode table (`aco_opcodes.py`)."""
    comp_dir = str(mesa / "src/amd/compiler")
    if comp_dir not in sys.path:
        sys.path.insert(0, comp_dir)
    ao = importlib.import_module("aco_opcodes")
    for name in names:
        inst = ao.instructions.get(name)
        if inst is None or inst.op.gfx12 == -1:
            raise SystemExit(f"{name} has no gfx12 opcode in aco_opcodes.py")
        out.append(f"pub const OP_{name.upper()}: u32 = 0x{inst.op.gfx12:03x};")


def spirv(mesa, spec, out):
    """SPIR-V opcodes, operand enums, and GLSL.std.450 opcodes from mesa's pinned grammar/headers."""
    grammar = json.loads((mesa / "src/compiler/spirv/spirv.core.grammar.json").read_text())
    magic = int(grammar["magic_number"], 0)
    out.append(f"pub const SPIRV_MAGIC: u32 = 0x{magic:08x};")
    by_op = {i["opname"]: i["opcode"] for i in grammar["instructions"]}
    for name in spec.get("opcodes", []):
        if name not in by_op:
            raise SystemExit(f"SPIR-V opcode {name} not in grammar")
        out.append(f"pub const {name.upper()}: u16 = {by_op[name]};")
    kinds = {k["kind"]: k for k in grammar["operand_kinds"]}
    for kind, prefix, names in spec.get("enums", []):
        k = kinds.get(kind)
        if k is None:
            raise SystemExit(f"SPIR-V operand kind {kind} not in grammar")
        by_name = {e["enumerant"]: e["value"] for e in k["enumerants"]}
        for name in names:
            if name not in by_name:
                raise SystemExit(f"SPIR-V {kind}.{name} not in grammar")
            val = by_name[name]
            if isinstance(val, str):
                val = int(val, 0)
            out.append(f"pub const {prefix}_{name.upper()}: u32 = {val};")
    glsl = spec.get("glsl_std_450", [])
    if glsl:
        header = (mesa / "src/compiler/spirv/GLSL.std.450.h").read_text()
        for name in glsl:
            m = re.search(rf"\bGLSLstd450{name}\s*=\s*(\d+)\s*,", header)
            if not m:
                raise SystemExit(f"GLSLstd450{name} not in GLSL.std.450.h")
            out.append(f"pub const GLSL_STD_450_{name.upper()}: u32 = {int(m.group(1))};")


def spirv_operands(mesa, out):
    """Per-opcode SPIR-V operand shapes and bitmask/enum parameter tables from
    mesa's pinned `spirv.core.grammar.json`."""
    grammar = json.loads((mesa / "src/compiler/spirv/spirv.core.grammar.json").read_text())
    kinds = {k["kind"]: k for k in grammar["operand_kinds"]}

    param_enums = {
        k["kind"]
        for k in grammar["operand_kinds"]
        if k["category"] in ("BitEnum", "ValueEnum")
        and any(e.get("parameters") for e in k.get("enumerants", []))
    }
    expected_param_enums = {
        "ImageOperands",
        "MemoryAccess",
        "LoopControl",
        "TensorOperands",
        "TensorAddressingOperands",
        "Decoration",
        "ExecutionMode",
    }
    if param_enums != expected_param_enums:
        raise SystemExit(
            f"unexpected parameter-bearing SPIR-V enums: {sorted(param_enums ^ expected_param_enums)}"
        )

    def is_single_word_non_id(kind):
        cat = kinds[kind]["category"]
        return kind in ("LiteralInteger", "LiteralFloat", "LiteralExtInstInteger") or (
            cat in ("ValueEnum", "BitEnum") and kind not in param_enums
        )

    # Verify LoopControl parameters never carry ids (so OpLoopMerge has Tail::None).
    for e in kinds["LoopControl"]["enumerants"]:
        for p in e.get("parameters", []):
            if kinds[p["kind"]]["category"] == "Id":
                raise SystemExit(f"LoopControl.{e['enumerant']} has an id parameter")

    def bitmask_params(kind_name):
        entries = []
        for e in kinds[kind_name]["enumerants"]:
            params = e.get("parameters", [])
            if not params:
                continue
            val = int(e["value"], 0) if isinstance(e["value"], str) else e["value"]
            if val == 0 or (val & (val - 1)) != 0:
                raise SystemExit(
                    f"{kind_name}.{e['enumerant']} value 0x{val:x} is not a single bit"
                )
            id_flags = []
            for p in params:
                pk = p["kind"]
                if kinds[pk]["category"] == "Id":
                    id_flags.append(True)
                elif is_single_word_non_id(pk):
                    id_flags.append(False)
                else:
                    raise SystemExit(f"{kind_name}.{e['enumerant']} has complex param {pk}")
            if len(set(id_flags)) != 1:
                raise SystemExit(f"{kind_name}.{e['enumerant']} mixes id and non-id parameters")
            entries.append((val, len(params), id_flags[0]))
        entries.sort(key=lambda x: x[0])
        return entries

    def value_enum_id_params(kind_name):
        entries = []
        for e in kinds[kind_name]["enumerants"]:
            params = e.get("parameters", [])
            if not params:
                continue
            id_flags = [kinds[p["kind"]]["category"] == "Id" for p in params]
            if not any(id_flags):
                continue
            if not all(id_flags):
                raise SystemExit(f"{kind_name}.{e['enumerant']} mixes id and non-id parameters")
            val = int(e["value"], 0) if isinstance(e["value"], str) else e["value"]
            entries.append((val, len(params)))
        entries.sort(key=lambda x: x[0])
        return entries

    shapes = []
    seen_ops = set()
    for inst in grammar["instructions"]:
        op = inst["opcode"]
        name = inst["opname"]
        if op in seen_ops:
            raise SystemExit(f"duplicate SPIR-V opcode {op} ({name})")
        seen_ops.add(op)
        ops = inst.get("operands", [])
        has_type = bool(ops and ops[0]["kind"] == "IdResultType")
        idx = 1 if has_type else 0
        has_result = bool(idx < len(ops) and ops[idx]["kind"] == "IdResult")
        if has_result:
            idx += 1
        rem = ops[idx:]
        if any(o["kind"] in ("IdResultType", "IdResult") for o in rem):
            raise SystemExit(f"{name} has IdResultType/IdResult after leading positions")

        prefix_ids = 0
        prefix_len = 0
        tail = "Tail::None"
        j = 0
        while j < len(rem):
            k = rem[j]["kind"]
            q = rem[j].get("quantifier")
            cat = kinds[k]["category"]
            if q == "*":
                if j != len(rem) - 1:
                    raise SystemExit(f"{name} has operands after `*` operand {k}")
                if cat == "Id" or k == "PairIdRefIdRef":
                    tail = "Tail::Ids"
                elif k == "PairLiteralIntegerIdRef":
                    tail = "Tail::PairLitId"
                elif k == "PairIdRefLiteralInteger":
                    tail = "Tail::PairIdLit"
                elif is_single_word_non_id(k):
                    tail = "Tail::None"
                else:
                    raise SystemExit(f"{name}: unhandled `*` operand {k}")
                break
            if cat == "Id":
                prefix_ids |= 1 << j
                j += 1
            elif is_single_word_non_id(k):
                j += 1
            elif k == "ImageOperands":
                if j != len(rem) - 1:
                    raise SystemExit(f"{name} has operands after ImageOperands")
                tail = "Tail::ImageOperands"
                break
            elif k == "MemoryAccess":
                if j == len(rem) - 1 or (
                    j == len(rem) - 2 and rem[j + 1]["kind"] == "MemoryAccess"
                ):
                    tail = "Tail::MemoryAccess"
                elif j == len(rem) - 2 and rem[j + 1]["kind"] == "TensorAddressingOperands":
                    tail = "Tail::MemoryAccessThenTensorAddr"
                else:
                    raise SystemExit(f"{name} has unexpected operands after MemoryAccess")
                break
            elif k == "TensorOperands":
                if j != len(rem) - 1:
                    raise SystemExit(f"{name} has operands after TensorOperands")
                tail = "Tail::TensorOperands"
                break
            elif k == "LoopControl":
                if j != len(rem) - 1:
                    raise SystemExit(f"{name} has operands after LoopControl")
                tail = "Tail::None"
                break
            elif k == "LiteralString":
                if all(o["kind"] == "LiteralString" for o in rem[j:]):
                    tail = "Tail::None"
                elif (
                    j == len(rem) - 2
                    and rem[j + 1]["kind"] == "IdRef"
                    and rem[j + 1].get("quantifier") == "*"
                ):
                    tail = "Tail::StringThenIds"
                else:
                    raise SystemExit(f"{name} has unexpected operands after LiteralString")
                break
            elif k == "LiteralContextDependentNumber":
                if j != len(rem) - 1:
                    raise SystemExit(f"{name} has operands after LiteralContextDependentNumber")
                tail = "Tail::None"
                break
            elif k == "LiteralSpecConstantOpInteger":
                if j != len(rem) - 1:
                    raise SystemExit(f"{name} has operands after LiteralSpecConstantOpInteger")
                tail = "Tail::SpecConstantOp"
                break
            elif k == "Decoration":
                if j != len(rem) - 1:
                    raise SystemExit(f"{name} has operands after Decoration")
                tail = "Tail::Decoration"
                break
            elif k == "ExecutionMode":
                if j != len(rem) - 1:
                    raise SystemExit(f"{name} has operands after ExecutionMode")
                tail = "Tail::ExecutionMode"
                break
            else:
                raise SystemExit(f"{name}: unhandled operand kind {k} (quantifier {q})")
        prefix_len = j
        if prefix_len > 16:
            raise SystemExit(f"{name} prefix_len {prefix_len} exceeds u16 bitmask")
        shapes.append((op, has_type, has_result, prefix_len, prefix_ids, tail, name))

    shapes.sort(key=lambda x: x[0])

    out += [
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub enum Tail {",
        "    None,",
        "    Ids,",
        "    PairLitId,",
        "    PairIdLit,",
        "    ImageOperands,",
        "    MemoryAccess,",
        "    TensorOperands,",
        "    MemoryAccessThenTensorAddr,",
        "    StringThenIds,",
        "    Decoration,",
        "    ExecutionMode,",
        "    SpecConstantOp,",
        "}",
        "",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct OpShape {",
        "    pub has_type: bool,",
        "    pub has_result: bool,",
        "    pub prefix_len: u8,",
        "    pub prefix_ids: u16,",
        "    pub tail: Tail,",
        "}",
        "",
        "/// `(bit_mask, word_count, is_id)` in ascending bit order.",
        "pub type BitParam = (u32, u8, bool);",
        "",
    ]

    for const_name, kind_name in (
        ("IMAGE_OPERANDS_PARAMS", "ImageOperands"),
        ("MEMORY_ACCESS_PARAMS", "MemoryAccess"),
        ("TENSOR_OPERANDS_PARAMS", "TensorOperands"),
        ("TENSOR_ADDRESSING_PARAMS", "TensorAddressingOperands"),
    ):
        entries = bitmask_params(kind_name)
        out.append(f"pub const {const_name}: &[BitParam] = &[")
        for val, count, is_id in entries:
            out.append(f"    (0x{val:08x}, {count}, {'true' if is_id else 'false'}),")
        out += ["];", ""]

    for const_name, kind_name in (
        ("DECORATION_ID_PARAMS", "Decoration"),
        ("EXECUTION_MODE_ID_PARAMS", "ExecutionMode"),
    ):
        entries = value_enum_id_params(kind_name)
        out.append(f"pub const {const_name}: &[(u32, u8)] = &[")
        for val, count in entries:
            out.append(f"    ({val}, {count}),")
        out += ["];", ""]

    out.append(f"pub const OP_SHAPES: &[(u16, OpShape)] = &[")
    for op, has_type, has_result, prefix_len, prefix_ids, tail, _name in shapes:
        ht = "true" if has_type else "false"
        hr = "true" if has_result else "false"
        out.append(
            f"    ({op}, OpShape {{ has_type: {ht}, has_result: {hr}, "
            f"prefix_len: {prefix_len}, prefix_ids: 0x{prefix_ids:04x}, tail: {tail} }}),"
        )
    out += [
        "];",
        "",
        "pub fn op_shape(opcode: u16) -> Option<OpShape> {",
        "    OP_SHAPES",
        "        .binary_search_by_key(&opcode, |&(op, _)| op)",
        "        .ok()",
        "        .map(|i| OP_SHAPES[i].1)",
        "}",
    ]


def generate(mesa, pin, entry, tool):
    data = json.loads((mesa / entry["table"]).read_text()) if "table" in entry else {}
    out = [
        f"//! {entry['doc']}",
        "//!",
        f"//! Generated mechanically from mesa {pin['tag']} ({pin['commit']})",
        f"//! {'`' + entry['table'] + '`, ' if 'table' in entry else ''}{entry['source']}.",
        "//!",
        "//! Upstream's copyright and license notice is in `NOTICE`.",
        "",
    ]
    if "formats" in entry:
        formats(mesa, entry["formats"], out)
    if "format_caps" in entry:
        format_caps(mesa, tool, entry["format_caps"], out)
    if "preamble" in entry:
        preamble(mesa, tool, entry["preamble"], out)
    if "state" in entry:
        state(mesa, tool, entry["state"], out)
    if "addrlib_cases" in entry:
        addrlib_cases(mesa, tool, entry["addrlib_cases"], out)
    if "isa_gfx12" in entry:
        isa_gfx12(mesa, entry["isa_gfx12"], out)
    if "spirv" in entry:
        spirv(mesa, entry["spirv"], out)
    if entry.get("spirv_operands"):
        spirv_operands(mesa, out)
    for engine, packet, name in entry.get("pm4_fields", []):
        dw, shift, mask = field(data["pm4_packets"], engine, packet, name)
        rust = f"{engine}_{packet}_{name}".upper()
        out.append(
            f"pub const {rust}: (usize, Field) = ({dw}, Field::extracted({shift}, 0x{mask:08x}));"
        )
    for engine, packet, name, value in entry.get("pm4_enums", []):
        e = find(data["pm4_packets"][engine], packet)["enum"][name].get(value)
        if e is None:
            raise SystemExit(f"{engine} {packet}.{name} has no {value}")
        out.append(f"pub const {f'{engine}_{packet}_{name}_{value}'.upper()}: u32 = {e['value']};")
    rsrc(data, out, entry)
    d = entry.get("c_defines")
    if d:
        text = (mesa / d["header"]).read_text()
        for name in d["names"]:
            m = re.search(rf"^#define {name}\s+(0x[0-9a-fA-F]+|\d+)\s*$", text, re.M)
            if not m:
                raise SystemExit(f"{name} is not a plain number in {d['header']}")
            out.append(f"pub const {name}: u32 = 0x{int(m.group(1), 0):08x};")
    c = entry.get("c_enums")
    if c:
        for name in c["names"]:
            out.append(f"pub const {name}: u32 = {c_enum(mesa, c['header'], name)};")
    return "\n".join(out) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--mesa", type=pathlib.Path, required=True, help="the pinned mesa tree")
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    tool = pathlib.Path(__file__).resolve().parent
    pin = tomllib.loads((tool / "pin.toml").read_text())
    manifest = json.loads((tool / "manifest.json").read_text())
    stale = []
    # Each file is generated apart, most of the time spent waiting on a
    # compiler or a probe, so they are generated side by side.
    with concurrent.futures.ThreadPoolExecutor() as pool:
        made = list(pool.map(lambda e: generate(args.mesa, pin, e, tool), manifest["files"]))
    for entry, content in zip(manifest["files"], made):
        out = tool.parent.parent / entry["output"]
        # In the core a field is a type of its own, which lives at the core's root.
        if entry["output"].startswith("core/src/"):
            content = re.sub(
                r": \(u32, u32\) = \((\d+), (0x[0-9a-f]+)\);",
                r": Field = Field::extracted(\1, \2);",
                content,
            )
        if "Field::extracted(" in content:
            up = "super::" * len(pathlib.PurePath(entry["output"]).relative_to("core/src").parts)
            head, body = content.split("\n\n", 1)
            content = f"{head}\n\nuse {up}reg::Field;\n\n{body}"
        # A table in a module its crate keeps to itself is not exported.
        if entry.get("crate_private"):
            content = re.sub(r"^pub ", "pub(crate) ", content, flags=re.M)
        # What only the tests read, as their expected values, is compiled only for them:
        # an item by its name, and a struct's field wherever it is declared or filled.
        for name in entry.get("test_only", []):
            item = rf"^( *)((?:pub(?:\(crate\))? )?(?:(?:const|static|fn|struct) )?{name}\b)"
            content, n = re.subn(item, r"\1#[cfg(test)]\n\1\2", content, flags=re.M)
            if n == 0:
                raise SystemExit(f"{entry['output']}: nothing named {name} to keep for tests")
        if args.check:
            if not out.exists() or out.read_text() != content:
                stale.append(entry["output"])
        else:
            out.parent.mkdir(parents=True, exist_ok=True)
            out.write_text(content)
            print(f"wrote {entry['output']}")
    if args.check:
        for s in stale:
            print(f"out of date: {s}", file=sys.stderr)
        if stale:
            return 1
        print(f"verified {len(manifest['files'])} files")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
