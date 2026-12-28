#!/usr/bin/env python3
"""Extract gfx12 instructions from AMD's machine-readable RDNA4 ISA into rows
of Rust, those the code names: each one's opcode, the decoder's name for it,
its shape and its encoding's table, and the fields of the encodings, by AMD's
own names. What a row means is `compiler/src/gfx12/isa.rs`.

An instruction's opcode is the same in an encoding and its literal and DPP
forms, and a VOP1, VOP2 or VOPC instruction's VOP3 opcode is its own plus an
offset that depends only on the encoding; both are checked over the whole ISA,
and the offsets are written out too.
"""

import pathlib
import re
import sys
import xml.etree.ElementTree as ET
import zipfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))

import extracted

OUTPUT = "compiler/src/gfx12/isa_defs.rs"
XML = "amdgpu_isa_rdna4.xml"
REACHED = re.compile(r"IMAGE_SAMPLE(_C)?(_D|_L|_B|_LZ)?(_O)?")
FORMS = ("_INST_LITERAL", "_VOP_DPP8", "_VOP_DPP16")
PROMOTED = ("VOP1", "VOP2", "VOPC")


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


def short(enc):
    return enc.removeprefix("ENC_").removesuffix("_ENC")


def home(encodings):
    """The encoding an instruction is emitted in: its own before VOP3's, which
    any VOP1, VOP2 or VOPC instruction can be promoted to."""
    return next((e for e in encodings if e not in ("ENC_VOP3", "VOP3_SDST_ENC")), encodings[0])


def fields(root):
    """Each field of an encoding, as its first bit counted from the
    instruction's own and how many it has, one that lies in two places numbered
    by the first of its bits each holds; and what `ENCODING` is, where that is
    one thing. A DPP form's own fields are said once, from the start of the
    dword it adds."""
    facts = {}
    for e in root.iter("Encoding"):
        name, start = short(e.findtext("EncodingName")), 0
        for form in ("DPP8", "DPP16"):
            if name.endswith(f"_VOP_{form}"):
                plain = 64 if name.startswith("VOP3") else 32
                name, start = form, plain
        for f in e.iter("Field"):
            field, held = f.findtext("FieldName"), 0
            places = sorted(f.iter("Range"), key=lambda r: int(r.get("Order") or 0))
            for r in places:
                at, bits = int(r.findtext("BitOffset")) - start, int(r.findtext("BitCount"))
                said = f"{name}_{field}" + (f"_{held}" if len(places) > 1 else "")
                held += bits
                if at < 0:
                    continue
                if facts.setdefault(said, ("(u8, u8)", f"({at}, {bits})"))[1] != f"({at}, {bits})":
                    raise SystemExit(f"{said} lies in two places")
                if field == "ENCODING":
                    worth = {
                        int(i.text, 2) >> at & (1 << bits) - 1
                        for i in e.find("EncodingIdentifiers")
                    }
                    if len(worth) == 1:
                        facts[f"{said}_IS"] = ("u32", f"0b{worth.pop():0{bits}b}")
    return facts


def generate(archive, pin, _):
    with zipfile.ZipFile(archive) as z:
        root = ET.fromstring(z.read(XML))
    ops = opcodes(root)
    named = set(extracted.asked(OUTPUT))
    variants = {n: "".join(part.capitalize() for part in n.split("_")) for n in ops}
    for _, _, code in extracted.parts():
        named.update(re.findall(r"\bOp::(\w+)", code))
    out = extracted.head(
        "GFX12 ISA instructions: each one's opcode under the encoding it is emitted\n"
        "//! in, its name, its operands' sizes and what it does to memory, and the table\n"
        "//! of its encoding; where VOP3 places a VOP1, VOP2 or VOPC opcode; and where an\n"
        "//! encoding's fields lie.",
        f"AMD's machine-readable GPU ISA, release {pin['release']}",
        f"(`{pin['url']}`), `{XML}`, by `tools/extract-isa/extract.py`.",
    )
    rows = {}
    for ins in root.iter("Instruction"):
        name = ins.findtext("InstructionName")
        if f"OP_{name}" in named or variants[name] in named or REACHED.fullmatch(name):
            enc = home(list(ops[name]))
            rows.setdefault(short(enc), []).append(
                f"    OP_{name} = 0x{ops[name][enc]:03x}, {variants[name]}, "
                f'"{name.lower()}", {shape(ins, enc)};'
            )
    facts = fields(root)
    out += [
        "pub use super::isa::{",
        "    ATOMIC, BRANCH, CONDITIONAL, EXEC, LOAD, MASK, MATRIX, STORE, Shape, TERMINATOR, TRANS,",
        "};",
        "",
        "isa! {",
    ]
    for enc, said in rows.items():
        out += [f"{enc} {{", *said, "}"]
    out += ["}", ""]
    for enc, off in vop3_offsets(ops).items():
        out.append(f"pub const VOP3_FROM_{enc}: u32 = 0x{off:03x};")
    return {OUTPUT: "\n".join(out + extracted.written(OUTPUT, facts)) + "\n"}


if __name__ == "__main__":
    sys.exit(extracted.door("--isa", "the pinned ISA archive", __file__, generate))
