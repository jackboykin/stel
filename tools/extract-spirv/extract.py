#!/usr/bin/env python3
"""Extract SPIR-V facts from a pinned SPIRV-Headers' machine-readable grammars
into plain Rust:

- the magic number, and the opcodes and operand enumerants manifest.json
  names, from `spirv.core.grammar.json`; the GLSL.std.450 instructions it
  names from `extinst.glsl.std.450.grammar.json`;
- every core instruction's operand shape: whether it has a result type and a
  result, how many words every instance carries, which of its leading operands
  are ids, and how its tail is laid out, with the parameter tables of the enums
  whose enumerants take parameters; and how many operands each GLSL.std.450
  instruction takes.
"""

import argparse
import json
import pathlib
import re
import sys
import tomllib

GRAMMARS = "include/spirv/unified1"


def spirv(grammar, glsl_grammar, spec, out):
    """SPIR-V opcodes, operand enums, and GLSL.std.450 opcodes."""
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
    by_glsl = {i["opname"]: i["opcode"] for i in glsl_grammar["instructions"]}
    for name in spec.get("glsl_std_450", []):
        if name not in by_glsl:
            raise SystemExit(f"GLSL.std.450 {name} not in its grammar")
        out.append(f"pub const GLSL_STD_450_{name.upper()}: u32 = {by_glsl[name]};")


def spirv_operands(grammar, glsl_grammar, out):
    """Per-opcode SPIR-V operand shapes and bitmask/enum parameter tables."""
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
        # Every operand takes a word or more, and none follows an optional one.
        needs = next((k for k, o in enumerate(ops) if "quantifier" in o), len(ops))
        if any("quantifier" not in o for o in ops[needs:]):
            raise SystemExit(f"{name} has a required operand after an optional one")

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
        shapes.append((op, has_type, has_result, needs, prefix_len, prefix_ids, tail, name))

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
        "    pub name: &'static str,",
        "    pub has_type: bool,",
        "    pub has_result: bool,",
        "    pub needs: u8,",
        "    pub prefix_len: u8,",
        "    pub prefix_ids: u16,",
        "    pub tail: Tail,",
        "}",
        "",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct BitParam {",
        "    pub bit_mask: u32,",
        "    pub word_count: u8,",
        "    pub is_id: bool,",
        "}",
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
            out.append(
                f"    BitParam {{ bit_mask: 0x{val:08x}, word_count: {count}, is_id: {'true' if is_id else 'false'} }},"
            )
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
    for op, has_type, has_result, needs, prefix_len, prefix_ids, tail, name in shapes:
        ht = "true" if has_type else "false"
        hr = "true" if has_result else "false"
        out.append(
            f'    ({op}, OpShape {{ name: "{name}", has_type: {ht}, has_result: {hr}, '
            f"needs: {needs}, prefix_len: {prefix_len}, prefix_ids: 0x{prefix_ids:04x}, "
            f"tail: {tail} }}),"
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
        "",
        "pub const GLSL_STD_450_OPERANDS: &[(u32, u8)] = &[",
    ]
    takes = []
    for inst in glsl_grammar["instructions"]:
        operands = inst.get("operands", [])
        if any(o["kind"] != "IdRef" or "quantifier" in o for o in operands):
            raise SystemExit(f"GLSL.std.450 {inst['opname']} takes more than plain ids")
        takes.append((inst["opcode"], len(operands)))
    out += [f"    ({op}, {n})," for op, n in sorted(takes)]
    out += [
        "];",
        "",
        "pub fn glsl_std_450_operands(inst: u32) -> Option<u8> {",
        "    GLSL_STD_450_OPERANDS",
        "        .binary_search_by_key(&inst, |&(op, _)| op)",
        "        .ok()",
        "        .map(|i| GLSL_STD_450_OPERANDS[i].1)",
        "}",
    ]


def preamble(pin, doc, sources):
    return [
        f"//! {doc}",
        "//!",
        f"//! Generated mechanically from SPIRV-Headers {pin['tag']} ({pin['commit']})",
        f"//! {sources} by `tools/extract-spirv/extract.py`.",
        "//!",
        "//! Upstream's copyright and license notice is in `NOTICE`.",
        "",
    ]


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--headers", type=pathlib.Path, required=True, help="the pinned SPIRV-Headers tree"
    )
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()
    tool = pathlib.Path(__file__).resolve().parent
    pin = tomllib.loads((tool / "pin.toml").read_text())
    manifest = json.loads((tool / "manifest.json").read_text())
    grammars = args.headers / GRAMMARS
    grammar = json.loads((grammars / "spirv.core.grammar.json").read_text())
    glsl = json.loads((grammars / "extinst.glsl.std.450.grammar.json").read_text())

    defs = preamble(
        pin,
        "SPIR-V binary magic, instruction opcodes, operand enums, and GLSL.std.450 extended instructions.",
        "`spirv.core.grammar.json` and `extinst.glsl.std.450.grammar.json`",
    )
    spirv(grammar, glsl, manifest, defs)
    operands = preamble(
        pin,
        "SPIR-V instruction operand shapes (result/type presence, words needed, id positions, and mask/enum parameter layouts), and GLSL.std.450 operand counts.",
        "`spirv.core.grammar.json` and `extinst.glsl.std.450.grammar.json`",
    )
    spirv_operands(grammar, glsl, operands)
    made = {
        manifest["defs"]: "\n".join(defs) + "\n",
        manifest["operands"]: re.sub(
            r"^pub ", "pub(crate) ", "\n".join(operands) + "\n", flags=re.M
        ),
    }
    stale = []
    for name, content in made.items():
        out = tool.parent.parent / name
        if args.check:
            if not out.exists() or out.read_text() != content:
                stale.append(name)
        else:
            out.write_text(content)
            print(f"wrote {name}")
    for s in stale:
        print(f"out of date: {s}", file=sys.stderr)
    if args.check and not stale:
        print(f"verified {len(made)} files")
    return 1 if stale else 0


if __name__ == "__main__":
    raise SystemExit(main())
