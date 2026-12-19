#!/usr/bin/env python3
"""Extract gfx12 instructions from AMD's machine-readable RDNA4 ISA into Rust,
for those manifest.json names under the encoding each is emitted in: each
one's opcode, the decoder's name for it, its shape and its encoding's table,
by AMD's own names.

An instruction's opcode is the same in an encoding and its literal and DPP
forms, and a VOP1, VOP2 or VOPC instruction's VOP3 opcode is its own plus an
offset that depends only on the encoding; both are checked over the whole ISA,
and the offsets are written out too.
"""

import argparse
import json
import pathlib
import sys
import tomllib
import xml.etree.ElementTree as ET
import zipfile

FORMS = ("_INST_LITERAL", "_VOP_DPP8", "_VOP_DPP16")
PROMOTED = ("VOP1", "VOP2", "VOPC")


# One row an instruction: the constant the encoder writes, the variant the
# decoder answers with, AMD's name in lower case, and its shape.
MACRO = """\
/// What AMD's description says an instruction's operands are, in the encoding
/// it is listed under here. A size is in dwords of registers, and 0 where
/// there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// The register it writes.
    pub out: u8,
    /// Each operand it reads that its encoding names, but a lane mask.
    pub ins: [u8; 4],
    /// The source fields of its encoding it uses, a lane mask one of them.
    pub srcs: u8,
    /// The register that holds what it moves to or from memory.
    pub data: u8,
    /// The bytes of memory it reads or writes in each lane.
    pub mem: u8,
    pub flags: u16,
}

/// It reads memory into a register.
pub const LOAD: u16 = 1 << 0;
/// It writes memory and no register.
pub const STORE: u16 = 1 << 1;
/// It reads memory and writes it in one step.
pub const ATOMIC: u16 = 1 << 2;
/// It is in the transcendental subgroup.
pub const TRANS: u16 = 1 << 3;
/// It writes EXEC beside its destination.
pub const EXEC: u16 = 1 << 4;
/// It reads a lane mask its encoding names.
pub const MASK: u16 = 1 << 5;
/// It multiplies matrices, whose registers AMD counts for a wave of 32 lanes.
pub const MATRIX: u16 = 1 << 6;
pub const BRANCH: u16 = 1 << 7;
pub const CONDITIONAL: u16 = 1 << 8;
pub const TERMINATOR: u16 = 1 << 9;

macro_rules! isa {
    ($($enc:ident { $(
        $code:ident = $value:literal, $op:ident, $name:literal,
        $out:literal [$($in:literal)*] $srcs:literal $data:literal $mem:literal $flags:expr;
    )* })*) => {
        $($(pub const $code: u32 = $value;)*)*

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Op { $($($op,)*)* }

        const SHAPES: &[Shape] = &[$($(Shape {
            out: $out, ins: [$($in),*], srcs: $srcs, data: $data, mem: $mem, flags: $flags,
        },)*)*];

        impl Op {
            pub fn name(self) -> &'static str {
                match self { $($(Op::$op => $name,)*)* }
            }

            #[inline]
            pub fn shape(self) -> Shape {
                SHAPES[self as usize]
            }
        }

        $(pub const $enc: &[(u32, Op)] = &[$(($code, Op::$op),)*];)*
    };
}
""".splitlines()

REGISTERS = ("OPR_SDST", "OPR_SREG", "OPR_VGPR")
MEMORY = ("OPR_GPUMEM", "OPR_DSMEM")
DATA = ("VDATA", "VSRC", "DATA0", "SDATA")
SOURCES = ("SRC", "VSRC", "SSRC")
FLAGS = {
    "IsBranch": "BRANCH",
    "IsConditionalBranch": "CONDITIONAL",
    "IsProgramTerminator": "TERMINATOR",
}


def shape(ins, enc):
    """An instruction's row past its name: what it writes, reads and moves, from
    the operands and the groups AMD gives it in `enc`."""
    name = ins.findtext("InstructionName")
    forms = [e for e in ins.find("InstructionEncodings") if e.findtext("EncodingName") == enc]
    if not forms or (len(forms) > 1 and enc != "VOPDXY"):
        raise SystemExit(f"{name} has {len(forms)} forms named {enc}")
    operands = [
        {
            "field": o.findtext("FieldName") or "",
            "type": o.findtext("OperandType"),
            "dwords": -(-int(o.findtext("OperandSize")) // 32),
            "bytes": -(-int(o.findtext("OperandSize")) // 8),
            "in": o.get("Input") == "true",
            "out": o.get("Output") == "true",
            "implicit": o.get("IsImplicit") == "true",
        }
        for o in forms[0].find("Operands")
    ]
    named = [o for o in operands if not o["implicit"]]
    outs = [o["dwords"] for o in named if o["out"] and o["type"] in REGISTERS]
    ins_ = [o["dwords"] for o in named if o["in"] and o["type"] != "OPR_VCC"]
    masks = [o for o in named if o["in"] and o["type"] == "OPR_VCC"]
    if len(ins_) > 4:
        raise SystemExit(f"{name} reads {len(ins_)} operands")
    srcs = sum(o["field"].rstrip("XY0123456789") in SOURCES for o in named) + len(masks)
    group = ins.find("FunctionalGroup")
    subgroups = {s.text for s in group.iter("Subgroup")}
    out = outs[0] if outs else 0
    flags = []
    data = [o["dwords"] for o in named if o["field"] in DATA]
    if group.findtext("Name") in ("VMEM", "SMEM"):
        data = data or [out]
        flags.append("ATOMIC" if "ATOMIC" in subgroups else "LOAD" if out else "STORE")
    if len(data) > 1:
        raise SystemExit(f"{name} has {len(data)} data operands")
    mem = {o["bytes"] for o in operands if o["implicit"] and o["type"] in MEMORY}
    if len(mem) > 1:
        raise SystemExit(f"{name} moves memory of {len(mem)} sizes")
    flags += [f for f, g in (("TRANS", "TRANSCENDENTAL"), ("MATRIX", "WMMA")) if g in subgroups]
    if any(o["implicit"] and o["out"] and o["type"] == "OPR_SDST_EXEC" for o in operands):
        flags.append("EXEC")
    if masks:
        flags.append("MASK")
    flags += [
        FLAGS[f.tag] for f in ins.find("InstructionFlags") if f.text == "TRUE" and f.tag in FLAGS
    ]
    ins_ = " ".join(str(n) for n in ins_ + [0] * (4 - len(ins_)))
    return f"{out} [{ins_}] {srcs} {sum(data)} {sum(mem)} {' | '.join(flags) or 0}"


def base(enc):
    """The encoding a literal or DPP form extends: `VOP2_INST_LITERAL` is
    `ENC_VOP2`'s, `VOP3_SDST_ENC_VOP_DPP8` is `VOP3_SDST_ENC`'s."""
    for f in FORMS:
        if enc.endswith(f):
            enc = enc[: -len(f)]
            return enc if enc.endswith("_ENC") or enc == "VOPDXY" else f"ENC_{enc}"
    return enc


def opcodes(root):
    """Each instruction's opcode in each encoding it has."""
    ops = {}
    for ins in root.iter("Instruction"):
        name = ins.findtext("InstructionName")
        if name in ops:
            raise SystemExit(f"{name} is described twice")
        by_enc = ops[name] = {}
        for e in ins.find("InstructionEncodings"):
            enc = base(e.findtext("EncodingName"))
            op = e.find("Opcode")
            value = int(op.text, int(op.get("Radix")))
            if by_enc.setdefault(enc, value) != value:
                raise SystemExit(f"{name} has two opcodes in {enc} and its forms")
    return ops


def vop3_offsets(ops):
    offsets = {}
    for name, by_enc in ops.items():
        vop3 = by_enc.get("ENC_VOP3", by_enc.get("VOP3_SDST_ENC"))
        for enc in PROMOTED:
            if vop3 is None or f"ENC_{enc}" not in by_enc:
                continue
            off = vop3 - by_enc[f"ENC_{enc}"]
            if offsets.setdefault(enc, off) != off:
                raise SystemExit(
                    f"{name}'s VOP3 opcode is not its {enc} opcode + 0x{offsets[enc]:x}"
                )
    return offsets


def generate(archive, pin, manifest):
    with zipfile.ZipFile(archive) as z:
        root = ET.fromstring(z.read(manifest["xml"]))
    ops = opcodes(root)
    described = {ins.findtext("InstructionName"): ins for ins in root.iter("Instruction")}
    out = [
        "//! GFX12 ISA instructions: each one's opcode under the encoding it is emitted",
        "//! in, its name, its operands' sizes and what it does to memory, and the table",
        "//! of its encoding; and where VOP3 places a VOP1, VOP2 or VOPC opcode.",
        "//!",
        f"//! Generated mechanically from AMD's machine-readable GPU ISA, release {pin['release']}",
        f"//! (`{pin['url']}`), `{manifest['xml']}`, by `tools/extract-isa/extract.py`.",
        "//!",
        "//! Upstream's copyright and license notice is in `NOTICE`.",
        "",
        *MACRO,
        "isa! {",
    ]
    seen = set()
    for enc, names in manifest["opcodes"].items():
        out.append(f"{enc.removeprefix('ENC_').removesuffix('_ENC')} {{")
        for name in names:
            if name in seen:
                raise SystemExit(f"{name} is named twice")
            seen.add(name)
            if name not in ops:
                raise SystemExit(f"{name} is not an RDNA4 instruction")
            if enc not in ops[name]:
                raise SystemExit(f"{name} has no {enc} encoding")
            variant = "".join(part.capitalize() for part in name.split("_"))
            row = f'OP_{name} = 0x{ops[name][enc]:03x}, {variant}, "{name.lower()}"'
            out.append(f"    {row}, {shape(described[name], enc)};")
        out.append("}")
    out += ["}", ""]
    for enc, off in vop3_offsets(ops).items():
        out.append(f"pub const VOP3_FROM_{enc}: u32 = 0x{off:03x};")
    return "\n".join(out) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--isa", type=pathlib.Path, required=True, help="the pinned ISA archive")
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    tool = pathlib.Path(__file__).resolve().parent
    pin = tomllib.loads((tool / "pin.toml").read_text())
    manifest = json.loads((tool / "manifest.json").read_text())
    out = tool.parent.parent / manifest["output"]
    content = generate(args.isa, pin, manifest)
    if args.check:
        if not out.exists() or out.read_text() != content:
            print(f"out of date: {manifest['output']}", file=sys.stderr)
            return 1
        print(f"verified {manifest['output']}")
        return 0
    out.write_text(content)
    print(f"wrote {manifest['output']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
