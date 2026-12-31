#!/usr/bin/env python3
"""Extract SPIR-V facts from a pinned SPIRV-Headers' machine-readable grammars
into plain Rust:

- the magic number, and the opcodes, operand enumerants and GLSL.std.450
  instructions the code names;
- every core instruction's operand shape: whether it has a result type and a
  result, how many words every instance carries, which of its leading operands
  are ids, and how its tail is laid out, with the parameter tables of the enums
  whose enumerants take parameters; and how many operands each GLSL.std.450
  instruction takes. What a shape means is `compiler/src/spirv_operands.rs`.
"""

import json
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))

import extracted

DEFS = "compiler/src/spirv_defs.rs"
SHAPES = "compiler/src/spirv_shapes_defs.rs"
ENUMS = {
    "ExecutionModel": "EXEC_MODEL",
    "ExecutionMode": "EXEC_MODE",
    "StorageClass": "STORAGE",
    "Decoration": "DEC",
    "FPRoundingMode": "FP_ROUNDING",
    "BuiltIn": "BUILTIN",
    "Dim": "DIM",
    "ImageOperands": "IMAGE_OPERANDS",
    "Capability": "CAP",
    "Scope": "SCOPE",
    "MemoryAccess": "MEM_ACCESS",
    "MemorySemantics": "MEM_SEMANTICS",
    "GroupOperation": "GROUP_OP",
    "CooperativeMatrixLayout": "COOP_LAYOUT",
    "CooperativeMatrixUse": "COOP_USE",
    "CooperativeMatrixOperands": "COOP_OPERANDS",
    "FPEncoding": "FP_ENCODING",
}
LAST = {
    "ImageOperands": "ImageOperands",
    "TensorOperands": "TensorOperands",
    "LoopControl": "None",
    "LiteralContextDependentNumber": "None",
    "LiteralSpecConstantOpInteger": "SpecConstantOp",
    "Decoration": "Decoration",
    "ExecutionMode": "ExecutionMode",
}
REPEATED = {
    "PairIdRefIdRef": "Ids",
    "PairLiteralIntegerIdRef": "PairLitId",
    "PairIdRefLiteralInteger": "PairIdLit",
}
MASKS = {
    "IMAGE_OPERANDS_PARAMS": "ImageOperands",
    "MEMORY_ACCESS_PARAMS": "MemoryAccess",
    "TENSOR_OPERANDS_PARAMS": "TensorOperands",
    "TENSOR_ADDRESSING_PARAMS": "TensorAddressingOperands",
}
VALUES = {"DECORATION_ID_PARAMS": "Decoration", "EXECUTION_MODE_ID_PARAMS": "ExecutionMode"}


def value(enumerant):
    v = enumerant["value"]
    return int(v, 0) if isinstance(v, str) else v


def names(grammar, glsl):
    facts = {"SPIRV_MAGIC": ("u32", f"0x{int(grammar['magic_number'], 0):08x}")}
    for i in grammar["instructions"]:
        facts[i["opname"].upper()] = ("u16", f"{i['opcode']}")
    for kind in grammar["operand_kinds"]:
        if kind["kind"] in ENUMS:
            for e in kind["enumerants"]:
                for name in [e["enumerant"], *e.get("aliases", [])]:
                    facts[f"{ENUMS[kind['kind']]}_{name.upper()}"] = ("u32", f"{value(e)}")
    for i in glsl["instructions"]:
        facts[f"GLSL_STD_450_{i['opname'].upper()}"] = ("u32", f"{i['opcode']}")
    return extracted.written(DEFS, facts)


class Shapes:
    def __init__(self, grammar):
        self.kinds = {k["kind"]: k for k in grammar["operand_kinds"]}
        self.with_params = {
            name
            for name, k in self.kinds.items()
            if any(e.get("parameters") for e in k.get("enumerants", []))
        }
        known = {*MASKS.values(), *VALUES.values(), "LoopControl"}
        if self.with_params != known:
            raise SystemExit(f"enums with parameters: {self.with_params ^ known} are news")
        if any(ids for _, _, ids in self.params("LoopControl")):
            raise SystemExit("a LoopControl has an id for a parameter")

    def is_id(self, kind):
        return self.kinds[kind]["category"] == "Id"

    def is_word(self, kind):
        """Whether an operand is one word and no id."""
        return kind in ("LiteralInteger", "LiteralFloat", "LiteralExtInstInteger") or (
            self.kinds[kind]["category"] in ("ValueEnum", "BitEnum")
            and kind not in self.with_params
        )

    def params(self, kind):
        """Each enumerant with parameters: its value, how many, and whether they are ids."""
        rows = []
        for e in self.kinds[kind]["enumerants"]:
            of = [p["kind"] for p in e.get("parameters", [])]
            ids = {self.is_id(k) for k in of}
            if len(ids) > 1:
                raise SystemExit(f"{kind}.{e['enumerant']} mixes ids and others")
            if of:
                rows.append((value(e), len(of), ids.pop()))
        return sorted(rows)

    def mask(self, kind):
        rows = self.params(kind)
        if any(v.bit_count() != 1 for v, _, _ in rows):
            raise SystemExit(f"a {kind} with a parameter is not one bit")
        for e in self.kinds[kind]["enumerants"]:
            for p in e.get("parameters", []):
                if not self.is_id(p["kind"]) and not self.is_word(p["kind"]):
                    raise SystemExit(f"{kind}.{e['enumerant']} takes a {p['kind']}")
        return rows

    def tail(self, rest):
        """How the operands from the first that is neither an id nor a word
        are laid out, or None where that is not known."""
        (kind, many), after = rest[0], [k for k, _ in rest[1:]]
        if many == "*":
            if after:
                return None
            ids = "Ids" if self.is_id(kind) else "None" if self.is_word(kind) else None
            return REPEATED.get(kind, ids)
        if kind == "MemoryAccess" and after == ["TensorAddressingOperands"]:
            return "MemoryAccessThenTensorAddr"
        if kind == "MemoryAccess" and after in ([], ["MemoryAccess"]):
            return "MemoryAccess"
        if kind == "LiteralString" and rest[1:] == [("IdRef", "*")]:
            return "StringThenIds"
        if kind == "LiteralString" and set(after) <= {"LiteralString"}:
            return "None"
        return None if after else LAST.get(kind)

    def row(self, inst):
        name = inst["opname"]
        ops = [(o["kind"], o.get("quantifier")) for o in inst.get("operands", [])]
        has_type = [k for k, _ in ops[:1]] == ["IdResultType"]
        has_result = [k for k, _ in ops[has_type : has_type + 1]] == ["IdResult"]
        rest = ops[has_type + has_result :]
        if any(k in ("IdResultType", "IdResult") for k, _ in rest):
            raise SystemExit(f"{name} has its result after other operands")
        # Every operand takes a word or more, and none follows an optional one.
        needs = next((i for i, (_, many) in enumerate(ops) if many), len(ops))
        if any(not many for _, many in ops[needs:]):
            raise SystemExit(f"{name} has a required operand after an optional one")
        prefix = 0
        while prefix < len(rest) and rest[prefix][1] != "*":
            if not self.is_id(rest[prefix][0]) and not self.is_word(rest[prefix][0]):
                break
            prefix += 1
        tail = self.tail(rest[prefix:]) if rest[prefix:] else "None"
        if tail is None or prefix > 16:
            raise SystemExit(f"{name}: operands {rest} are laid out in no known way")
        ids = sum(1 << i for i in range(prefix) if self.is_id(rest[i][0]))
        return (
            f'({inst["opcode"]}, OpShape {{ name: "{name}", has_type: {str(has_type).lower()}, '
            f"has_result: {str(has_result).lower()}, needs: {needs}, prefix_len: {prefix}, "
            f"prefix_ids: 0x{ids:04x}, tail: Tail::{tail} }})"
        )


def shapes(grammar, glsl):
    of = Shapes(grammar)
    instructions = sorted(grammar["instructions"], key=lambda i: i["opcode"])
    if len({i["opcode"] for i in instructions}) != len(instructions):
        raise SystemExit("two instructions share an opcode")
    takes = []
    for i in sorted(glsl["instructions"], key=lambda i: i["opcode"]):
        operands = i.get("operands", [])
        if any(o["kind"] != "IdRef" or "quantifier" in o for o in operands):
            raise SystemExit(f"GLSL.std.450 {i['opname']} takes more than plain ids")
        takes.append(f"({i['opcode']}, {len(operands)})")
    tables = {
        name: (
            "BitParam",
            [
                f"BitParam {{ bit_mask: 0x{v:08x}, word_count: {n}, is_id: {str(ids).lower()} }}"
                for v, n, ids in of.mask(kind)
            ],
        )
        for name, kind in MASKS.items()
    }
    for name, kind in VALUES.items():
        tables[name] = ("(u32, u8)", [f"({v}, {n})" for v, n, ids in of.params(kind) if ids])
    tables["OP_SHAPES"] = ("(u16, OpShape)", [of.row(i) for i in instructions])
    tables["GLSL_STD_450_OPERANDS"] = ("(u32, u8)", takes)
    out = ["use crate::spirv_operands::{BitParam, OpShape, Tail};"]
    for name, (ty, rows) in tables.items():
        out += ["", f"pub const {name}: &[{ty}] = &[", *(f"    {r}," for r in rows), "];"]
    return out


def generate(headers, pin, _):
    at = headers / "include/spirv/unified1"
    grammar = json.loads((at / "spirv.core.grammar.json").read_text())
    glsl = json.loads((at / "extinst.glsl.std.450.grammar.json").read_text())
    made = (
        f"SPIRV-Headers {pin['tag']} ({pin['commit']})",
        "`spirv.core.grammar.json` and `extinst.glsl.std.450.grammar.json` by `tools/extract-spirv/extract.py`.",
    )
    outputs = {
        DEFS: (
            "SPIR-V binary magic, instruction opcodes, operand enums, and GLSL.std.450 extended instructions.",
            names(grammar, glsl),
        ),
        SHAPES: (
            "How each SPIR-V instruction's operands lie, and how many each GLSL.std.450 one takes.",
            shapes(grammar, glsl),
        ),
    }
    return {
        output: "\n".join(extracted.head(doc, *made) + lines) + "\n"
        for output, (doc, lines) in outputs.items()
    }


if __name__ == "__main__":
    sys.exit(extracted.door("--headers", "the pinned SPIRV-Headers tree", __file__, generate))
