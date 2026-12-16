#!/usr/bin/env python3
"""Extract gfx12 instructions from AMD's machine-readable RDNA4 ISA into Rust,
for those manifest.json names under the encoding each is emitted in: each
one's opcode, the decoder's name for it and its encoding's table, by AMD's
own names.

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
# decoder answers with, and AMD's name in lower case.
MACRO = """\
macro_rules! isa {
    ($($enc:ident { $($code:ident = $value:literal, $op:ident, $name:literal;)* })*) => {
        $($(pub const $code: u32 = $value;)*)*

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Op { $($($op,)*)* }

        impl Op {
            pub fn name(self) -> &'static str {
                match self { $($(Op::$op => $name,)*)* }
            }
        }

        $(pub const $enc: &[(u32, Op)] = &[$(($code, Op::$op),)*];)*
    };
}
""".splitlines()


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
    out = [
        "//! GFX12 ISA instructions: each one's opcode under the encoding it is emitted",
        "//! in, its name, and the table of its encoding; and where VOP3 places a VOP1,",
        "//! VOP2 or VOPC opcode.",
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
            out.append(f'    OP_{name} = 0x{ops[name][enc]:03x}, {variant}, "{name.lower()}";')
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
