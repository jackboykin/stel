#!/usr/bin/env python3
"""Extract the tables of the pinned H.264 specification into plain Rust.

The specification text comes from `pdftotext -layout`, page headers and footers
stripped. A table is read by a function named for it, which also proves of the
rows it read what the table's own shape promises: a table read wrong fails
here, not in a decoder.
"""

import argparse
import pathlib
import re
import subprocess
import sys
import tomllib

OUTPUT = "codec/src/h264/tables_defs.rs"
FOOTER = re.compile(r"^\s*(\d+\s+)?Rec\. ITU-T H\.264 \(V\d+\) \(\d+/\d+\)(\s+[ivxlc\d]+)?\s*$")


def body(spec_pdf):
    """The lines of the specification, page furniture dropped."""
    proc = subprocess.run(
        ["pdftotext", "-layout", str(spec_pdf), "-"],
        check=True,
        capture_output=True,
        text=True,
    )
    lines = (line.replace("\f", "") for line in proc.stdout.split("\n"))
    return [line for line in lines if not FOOTER.match(line)]


def table(lines, number, stop):
    """The lines of Table `number`, from its caption to the first line `stop`
    matches. A table that runs over pages repeats its caption, which is dropped."""
    caption = re.compile(rf"^\s*Table {re.escape(number)}( \((continued|concluded)\))? – [^.]*$")
    starts = [i for i, line in enumerate(lines) if caption.match(line)]
    if not starts:
        raise SystemExit(f"Table {number}: no caption")
    stop = re.compile(stop)
    rows = []
    for line in lines[starts[0] + 1 :]:
        if stop.match(line):
            return rows
        if not caption.match(line):
            rows.append(line)
    raise SystemExit(f"Table {number}: no end")


def cells(line):
    """A line split where two or more spaces stand."""
    return re.findall(r"\S+(?: \S+)*", line)


def prove(table_number, holds, what):
    if not holds:
        raise SystemExit(f"Table {table_number}: {what}")


def array(rows):
    """Rows of numbers as a Rust array of arrays."""
    return "[" + ", ".join("[" + ", ".join(map(str, row)) + "]" for row in rows) + "]"


def int_rows(rows, width):
    """The lines that are `width` integers and nothing else."""
    found = (line.split() for line in rows)
    return [
        list(map(int, row)) for row in found if len(row) == width and all(c.isdigit() for c in row)
    ]


def default_scaling_lists(lines):
    """Tables 7-3 and 7-4: Default_4x4 and Default_8x8 Intra/Inter scaling lists."""
    lists = {
        "Default_4x4_Intra": {},
        "Default_4x4_Inter": {},
        "Default_8x8_Intra": {},
        "Default_8x8_Inter": {},
    }
    for number, stop, size in (
        ("7-3", r"^\s*Table 7-4", 16),
        ("7-4", r"^log2_max_frame_num_minus4", 64),
    ):
        idx = None
        for line in table(lines, number, stop):
            row = line.split()
            if row[:1] == ["idx"]:
                idx = [int(c) for c in row[1:]]
            elif row and "[" in row[0] and "]" in row:
                name = row[0].split("[")[0]
                if name in lists:
                    vals = [int(c) for c in row[row.index("]") + 1 :]]
                    prove(number, idx is not None and len(vals) == len(idx), f"{name}: bad row")
                    lists[name].update(zip(idx, vals))
        for kind in ("Intra", "Inter"):
            name = f"Default_{4 if size == 16 else 8}x{4 if size == 16 else 8}_{kind}"
            found = lists[name]
            prove(number, sorted(found) == list(range(size)), f"{name}: missing indices")
            ordered = [found[i] for i in range(size)]
            prove(number, ordered[0] < ordered[-1] and all(1 <= v <= 255 for v in ordered), name)
            lists[name] = ordered
    return [
        "/// Table 7-3: `Default_4x4_Intra` and `Default_4x4_Inter`.",
        f"pub(super) const DEFAULT_4X4_INTRA: [u8; 16] = {lists['Default_4x4_Intra']};",
        f"pub(super) const DEFAULT_4X4_INTER: [u8; 16] = {lists['Default_4x4_Inter']};",
        "",
        "/// Table 7-4: `Default_8x8_Intra` and `Default_8x8_Inter`.",
        f"pub(super) const DEFAULT_8X8_INTRA: [u8; 64] = {lists['Default_8x8_Intra']};",
        f"pub(super) const DEFAULT_8X8_INTER: [u8; 64] = {lists['Default_8x8_Inter']};",
    ]


def intra_16x16(lines):
    """Table 7-11, the rows of mb_type 1 to 24."""
    rows = []
    for line in table(lines, "7-11", r"^The following semantics are assigned"):
        row = line.split()
        name = len(row) == 7 and re.fullmatch(r"I_16x16_(\d)_(\d)_(\d)", row[1])
        if not name:
            continue
        mode, chroma, luma = (int(cell) for cell in row[4:])
        prove("7-11", row[2:4] == ["na", "Intra_16x16"], f"mb_type {row[0]} is not Intra_16x16")
        prove("7-11", name.groups() == (str(mode), str(chroma), str(luma // 15)), row[1])
        prove("7-11", int(row[0]) == 1 + mode + 4 * chroma + 12 * (luma // 15), row[1])
        prove("7-11", luma in (0, 15) and mode < 4 and chroma < 3, row[1])
        rows.append([mode, chroma, luma])
    prove("7-11", len(rows) == 24, f"{len(rows)} Intra_16x16 rows")
    return [
        "/// Table 7-11: for `mb_type` 1 to 24 of an I slice, `Intra16x16PredMode`,",
        "/// `CodedBlockPatternChroma` and `CodedBlockPatternLuma`.",
        f"pub(super) const MB_TYPE_INTRA_16X16: [[u8; 3]; 24] = {array(rows)};",
    ]


PRED_MODE = {"Pred_L0": 0, "Pred_L1": 1, "BiPred": 2, "Direct": 3, "na": 255}
PRED_NAME = {"L0": 0, "L1": 1, "Bi": 2}


def inter(lines):
    """Tables 7-13, 7-14, 7-17 and 7-18: the types a slice codes, not those it infers."""
    source = []
    for number, name, count, what in (
        ("7-13", "MB_TYPE_P", 5, "`mb_type` 0 to 4 of a P or SP slice"),
        ("7-14", "MB_TYPE_B", 23, "`mb_type` 0 to 22 of a B slice"),
    ):
        rows = []
        for line in table(lines, number, r"^The following semantics are assigned"):
            row = line.split()
            if len(row) != 7 or not row[0].isdigit():
                continue
            parts, modes = (
                (255 if row[2] == "na" else int(row[2])),
                [PRED_MODE[c] for c in row[3:5]],
            )
            width, height = int(row[5]), int(row[6])
            prove(number, int(row[0]) == len(rows), f"mb_type {row[0]} is out of place")
            spelled = re.fullmatch(r"[PB]_(L0|L1|Bi)(?:_(L0|L1|Bi))?_(\d+)x(\d+)", row[1])
            if spelled:
                named = [PRED_NAME[m] if m else 255 for m in spelled.groups()[:2]]
                size = (int(spelled[3]), int(spelled[4]))
                prove(number, (modes, (width, height)) == (named, size), row[1])
                prove(number, parts == 256 // (width * height) == 2 - modes.count(255), row[1])
            else:
                prove(number, row[1] in ("P_8x8", "P_8x8ref0", "B_8x8", "B_Direct_16x16"), row[1])
                direct = row[1] == "B_Direct_16x16"
                prove(number, modes == [3 if direct else 255, 255], row[1])
                prove(number, (parts, width, height) == (255 if direct else 4, 8, 8), row[1])
            rows.append([parts, *modes, width, height])
        prove(number, len(rows) == count, f"{len(rows)} rows")
        source += [
            f"/// Table {number}: for {what}, `NumMbPart`, `MbPartPredMode` of",
            "/// the first partition and of the second, `MbPartWidth` and `MbPartHeight`. A",
            "/// mode is 0 for Pred_L0, 1 for Pred_L1, 2 for BiPred and 3 for Direct, and what",
            "/// is not applicable is 255.",
            f"pub(super) const {name}: [[u8; 5]; {count}] = {array(rows)};",
            "",
        ]
    for number, name, count, what in (
        ("7-17", "SUB_MB_TYPE_P", 4, "a P macroblock"),
        ("7-18", "SUB_MB_TYPE_B", 13, "a B macroblock"),
    ):
        rows = []
        for line in table(lines, number, r"^The following semantics are assigned"):
            row = line.split()
            if len(row) != 6 or not row[0].isdigit():
                continue
            parts, mode, width, height = int(row[2]), PRED_MODE[row[3]], int(row[4]), int(row[5])
            prove(number, int(row[0]) == len(rows), f"sub_mb_type {row[0]} is out of place")
            spelled = re.fullmatch(r"[PB]_(L0|L1|Bi)_(\d)x(\d)", row[1])
            if spelled:
                size = (int(spelled[2]), int(spelled[3]))
                prove(number, (mode, (width, height)) == (PRED_NAME[spelled[1]], size), row[1])
                prove(number, parts == 64 // (width * height), row[1])
            else:
                prove(number, row[1] == "B_Direct_8x8", row[1])
                prove(number, (parts, mode, width, height) == (4, 3, 4, 4), row[1])
            rows.append([parts, mode, width, height])
        prove(number, len(rows) == count, f"{len(rows)} rows")
        source += [
            f"/// Table {number}: for each `sub_mb_type` of {what}, `NumSubMbPart`,",
            "/// `SubMbPredMode`, a mode as above, `SubMbPartWidth` and `SubMbPartHeight`.",
            f"pub(super) const {name}: [[u8; 4]; {count}] = {array(rows)};",
            "",
        ]
    return source[:-1]


def coded_block_pattern(lines):
    """Table 9-4: (a) for ChromaArrayType 1 or 2, (b) for 0 or 3."""
    rows = table(lines, "9-4", r"^9\.2\s")
    split = next(i for i, line in enumerate(rows) if "(b) ChromaArrayType" in line)
    source = []
    for part, count, name, when in (
        (rows[:split], 48, "A", "1 or 2"),
        (rows[split:], 16, "B", "0 or 3"),
    ):
        found = int_rows(part, 3)
        prove("9-4", [row[0] for row in found] == list(range(count)), f"({name}) codeNum")
        for column in (1, 2):
            values = sorted(row[column] for row in found)
            prove("9-4", values == list(range(count)), f"({name}) is not one to one")
        source += [
            f"/// Table 9-4 ({name.lower()}): `coded_block_pattern` for each `codeNum`, with",
            f"/// `ChromaArrayType` {when}: in an Intra_4x4 or Intra_8x8 macroblock, and in an",
            "/// Inter one.",
            f"pub(super) const CODED_BLOCK_PATTERN_{name}: [[u8; 2]; {count}] = "
            f"{array(row[1:] for row in found)};",
        ]
    return source


BITS = re.compile(r"^[01]+(?: [01]+)*$")


def code_grid(number, rows, keys, columns):
    """Rows of `keys` integers and then `columns` code words or `-`, as one
    {key: code word} per column. A row with a cell missing is placed by the
    columns of the nearest row that has them all."""
    parsed = []
    for at, line in enumerate(rows):
        found = [(m.start(), m.group()) for m in re.finditer(r"\S+(?: \S+)*", line)]
        if len(found) <= keys or not all(text.isdigit() for _, text in found[:keys]):
            continue
        body = found[keys:]
        if all(BITS.match(text) or text == "-" for _, text in body):
            parsed.append((at, tuple(int(text) for _, text in found[:keys]), body))
    full = [(at, body) for at, _, body in parsed if len(body) == columns]
    codes = [{} for _ in range(columns)]
    for at, key, body in parsed:
        placed = range(columns)
        if len(body) != columns:
            _, near = min(full, key=lambda row: abs(row[0] - at))
            placed = [min(range(columns), key=lambda i: abs(near[i][0] - x)) for x, _ in body]
            prove(number, len(set(placed)) == len(body), f"row {key}: two cells in one column")
        for column, (_, text) in zip(placed, body):
            prove(number, key not in codes[column], f"row {key} twice")
            if text != "-":
                codes[column][key] = text.replace(" ", "")
    return codes


def code(number, name, words):
    """A code, {value: code word}, as the two tables `Code` is: proven to be a
    code no word of which begins another, and to decode each word to its value."""
    prove(number, len(set(words.values())) == len(words), f"{name}: a code word twice")
    ordered = sorted(words.values())
    prefix_free = all(not b.startswith(a) for a, b in zip(ordered, ordered[1:]))
    prove(number, prefix_free, f"{name}: a code word begins another")
    prove(number, max(map(len, ordered)) <= 16, f"{name}: a code word past 16 bits")
    entries = [(0, 0)]
    zeros = []
    for count in range(17):
        head = "0" * count + "1"
        group = {word: value for value, word in words.items() if word.startswith(head)}
        whole = [
            (word, value)
            for value, word in words.items()
            if word == "0" * len(word) and len(word) <= count
        ]
        if whole:
            zeros.append((0, len(entries)))
            entries.append((len(whole[0][0]), whole[0][1]))
        elif group:
            extra = max(len(word) for word in group) - len(head)
            zeros.append((extra, len(entries)))
            for rest in range(1 << extra):
                bits = format(rest, f"0{extra}b") if extra else ""
                match = [
                    (len(word), value)
                    for word, value in group.items()
                    if (head + bits).startswith(word)
                ]
                entries.append(match[0] if match else (0, 0))
        else:
            zeros.append((0, 0))
    for value, word in words.items():
        for fill in "01":
            peek = int((word + fill * 16)[:16], 2)
            count = 16 - peek.bit_length()
            extra, base = zeros[count]
            rest = (peek << (count + 1) & 0xFFFF) >> (16 - extra) if extra else 0
            prove(
                number,
                entries[base + rest] == (len(word), value),
                f"{name}: {word} is not read back",
            )
    return (
        "Code { zeros: ["
        + ", ".join(f"({extra}, {base})" for extra, base in zeros)
        + "], words: &["
        + ", ".join(f"({length}, {value})" for length, value in entries)
        + "] }"
    )


def codes(number, name, columns, value=lambda key: key[0]):
    return (
        "["
        + ", ".join(
            code(number, f"{name} {i}", {value(k): w for k, w in c.items()})
            for i, c in enumerate(columns)
        )
        + "]"
    )


def cavlc(lines):
    """Tables 9-5, 9-7, 9-8, 9-9 and 9-10."""
    coeff_token = code_grid("9-5", table(lines, "9-5", r"^9\.2\.2\s"), 2, 6)
    for column, most in zip(coeff_token, (16, 16, 16, 16, 4, 8)):
        keys = {(ones, total) for total in range(most + 1) for ones in range(min(total, 3) + 1)}
        prove("9-5", set(column) == keys, "a column is not every TrailingOnes and TotalCoeff")
    total_zeros = []
    for number, first, count in (("9-7", 1, 7), ("9-8", 8, 8)):
        columns = code_grid(number, table(lines, number, r"^\s*Table 9-[89] – "), 1, count)
        for at, column in enumerate(columns, first):
            prove(number, set(column) == {(n,) for n in range(16 - at + 1)}, f"tzVlcIndex {at}")
        total_zeros += columns
    rows = table(lines, "9-9", r"^\s*Table 9-10 – ")
    split = next(i for i, line in enumerate(rows) if "(b) Chroma DC 2x4" in line)
    chroma_dc = []
    for part, count, most in ((rows[:split], 3, 4), (rows[split:], 7, 8)):
        columns = code_grid("9-9", part, 1, count)
        for at, column in enumerate(columns, 1):
            prove("9-9", set(column) == {(n,) for n in range(most - at + 1)}, f"tzVlcIndex {at}")
        chroma_dc.append(columns)
    run_before = code_grid("9-10", table(lines, "9-10", r"^9\.2\.4\s"), 1, 7)
    for at, column in enumerate(run_before, 1):
        runs = range(at + 1) if at < 7 else range(15)
        prove("9-10", set(column) == {(n,) for n in runs}, f"zerosLeft {at}")
    return [
        "/// Table 9-5: `coeff_token` for `nC` of 0 and 1, of 2 and 3, of 4 to 7, of 8",
        "/// and over, of -1 and of -2. A value is `TrailingOnes( coeff_token )` and four",
        "/// times `TotalCoeff( coeff_token )`.",
        "pub(super) static COEFF_TOKEN: [Code; 6] = "
        + codes("9-5", "coeff_token", coeff_token, lambda key: key[0] + 4 * key[1])
        + ";",
        "",
        "/// Tables 9-7 and 9-8: `total_zeros` for `tzVlcIndex` 1 to 15.",
        "pub(super) static TOTAL_ZEROS: [Code; 15] = "
        + codes("9-7", "total_zeros", total_zeros)
        + ";",
        "",
        "/// Table 9-9 (a): `total_zeros` of a 2x2 chroma DC block, for `tzVlcIndex` 1 to 3.",
        "pub(super) static TOTAL_ZEROS_CHROMA_DC_2X2: [Code; 3] = "
        + codes("9-9", "total_zeros 2x2", chroma_dc[0])
        + ";",
        "",
        "/// Table 9-9 (b): `total_zeros` of a 2x4 chroma DC block, for `tzVlcIndex` 1 to 7.",
        "pub(super) static TOTAL_ZEROS_CHROMA_DC_2X4: [Code; 7] = "
        + codes("9-9", "total_zeros 2x4", chroma_dc[1])
        + ";",
        "",
        "/// Table 9-10: `run_before` for `zerosLeft` 1 to 6, and over 6.",
        "pub(super) static RUN_BEFORE: [Code; 7] = "
        + codes("9-10", "run_before", run_before)
        + ";",
    ]


def cabac_init(lines):
    """Tables 9-12 to 9-33: CABAC context initialisation (m, n) for I/SI and
    cabac_init_idc 0, 1, 2."""
    token_re = re.compile(r"^(-?\d+|na)$")
    caption_re = re.compile(
        r"^\s*Table (9-\d+) – Values of variables m and n for ctxIdx from ([^.]*)$"
    )
    start = next(i for i, line in enumerate(lines) if caption_re.match(line))
    end = next(
        i
        for i, line in enumerate(lines[start:], start)
        if re.match(r"^\s*9\.3\.1\.2\s+Initialization", line)
    )
    tables = {}
    current = None
    for line in lines[start:end]:
        line = line.replace("\u2212", "-")
        m = caption_re.match(line)
        if m:
            current = m.group(1)
            want = set()
            for a, b in re.findall(r"(\d+) to (\d+)", m.group(2)):
                want |= set(range(int(a), int(b) + 1))
            tables.setdefault(current, (want, []))
            continue
        tables[current][1].append(line)

    def val(text):
        return None if text == "na" else int(text)

    init = {}
    fixed_v16_typo = 0
    for number, (want, rows) in tables.items():
        got = {}
        vertical = not any(
            re.match(r"^\s*(I slices|[012])?\s*m\s+(-?\d|na)", line) for line in rows
        )
        if vertical:
            for line in rows:
                tokens = line.split()
                if not tokens or not all(token_re.match(t) for t in tokens):
                    continue
                prove(number, len(tokens) in (9, 18), f"unexpected row width {len(tokens)}")
                # H.264 V16 prints ctxIdx 641 where 541 belongs in Table 9-26.
                if (
                    number == "9-26"
                    and len(tokens) == 18
                    and tokens[0] == "497"
                    and tokens[9] == "641"
                ):
                    tokens[9] = "541"
                    fixed_v16_typo += 1
                for at in range(0, len(tokens), 9):
                    idx = int(tokens[at])
                    pairs = [
                        (val(tokens[at + 1 + 2 * i]), val(tokens[at + 2 + 2 * i])) for i in range(4)
                    ]
                    prove(number, idx not in got, f"ctxIdx {idx} given twice")
                    got[idx] = pairs
        else:
            header = None
            bands = []
            for line in rows:
                found = [(m.start(), m.group()) for m in re.finditer(r"\S+", line)]
                if not found:
                    continue
                if header is None:
                    if len(found) > 3 and all(t.isdigit() for _, t in found):
                        header = [(at + len(t) / 2, int(t)) for at, t in found]
                    continue
                m = re.match(r"^\s*(I slices|[012])?\s*([mn])(?=\s|$)", line)
                if m:
                    bands.append((m.group(1), m.group(2), []))
                    found = [
                        (m2.start() + m.end(), m2.group())
                        for m2 in re.finditer(r"\S+", line[m.end() :])
                    ]
                prove(number, bool(bands), f"unexpected row before m/n: {line}")
                prove(
                    number,
                    all(token_re.match(t) or t == "-" for _, t in found),
                    f"bad token in {line}",
                )
                bands[-1][2].extend(found)
            sets = []
            pending = None
            for label, which, pieces in bands:
                columns = [[] for _ in header]
                for at, text in pieces:
                    centre = at + len(text) / 2
                    nearest = min(range(len(header)), key=lambda i: abs(header[i][0] - centre))
                    columns[nearest].append(text)
                values = []
                for col in columns:
                    joined = "".join(col)
                    prove(number, bool(col) and bool(token_re.match(joined)), f"bad cell {col}")
                    values.append(val(joined))
                if which == "m":
                    pending = (label, values)
                else:
                    prove(number, label is None and pending is not None, "n without m")
                    sets.append((pending[0], list(zip(pending[1], values))))
            labels = [label for label, _ in sets]
            prove(
                number,
                labels in ([None], ["0", "1", "2"], ["I slices", "0", "1", "2"]),
                str(labels),
            )
            for at, (_, idx) in enumerate(header):
                if labels == [None]:
                    got[idx] = [sets[0][1][at]] * 4
                elif len(labels) == 3:
                    got[idx] = [(None, None)] + [s[1][at] for s in sets]
                else:
                    got[idx] = [s[1][at] for s in sets]
        prove(number, set(got) == want, f"got {len(got)} ctxIdx, caption names {len(want)}")
        for idx, pairs in got.items():
            prove(number, idx not in init, f"ctxIdx {idx} given by an earlier table")
            init[idx] = pairs

    prove("9-26", fixed_v16_typo == 1, f"expected 1 V16 typo fix, got {fixed_v16_typo}")
    prove("9-12..33", sorted(set(range(1024)) - set(init)) == [276], "missing ctxIdx != [276]")
    na_i = sorted(idx for idx, pairs in init.items() if pairs[0] == (None, None))
    prove("9-12..33", na_i == list(range(11, 60)), f"unexpected I-slice na range: {na_i}")
    rows = []
    for idx in range(1024):
        if idx == 276:
            rows.append([[0, 0]] * 4)
            continue
        pairs = init[idx]
        entry = []
        for s_idx, (m, n) in enumerate(pairs):
            if m is None:
                prove("9-12..33", s_idx == 0 and n is None, f"unexpected na at ctxIdx {idx}")
                entry.append([0, 0])
            else:
                prove("9-12..33", -128 <= m <= 127 and -128 <= n <= 127, f"i8 overflow at {idx}")
                entry.append([m, n])
        rows.append(entry)
    rendered = "[" + ", ".join(array(entry) for entry in rows) + "]"
    return [
        "/// Tables 9-12 to 9-33: `[m, n]` for each `ctxIdx` 0 to 1023, indexed by",
        "/// `[I/SI, cabac_init_idc 0, 1, 2]`. Unused entries (`ctxIdx` 276, and",
        "/// `11..=59` in I/SI slices) are `[0, 0]`.",
        f"pub(super) const CABAC_INIT: [[[i8; 2]; 4]; 1024] = {rendered};",
    ]


def cabac_tables(lines):
    """Tables 9-40, 9-43, 9-44 and 9-45."""
    names_40 = [
        "coded_block_flag",
        "significant_coeff_flag",
        "last_significant_coeff_flag",
        "coeff_abs_level_minus1",
    ]
    cat = {}
    for line in table(lines, "9-40", r"^9\.3\.3\.1\.1\s"):
        t = line.split()
        if t and t[0] in names_40 and len(t) == 15 and all(x.isdigit() for x in t[1:]):
            vals = [int(x) for x in t[1:]]
            prove("9-40", t[0] not in cat and all(0 <= v <= 47 for v in vals), t[0])
            cat[t[0]] = vals
    prove("9-40", set(cat) == set(names_40), "missing syntax element")
    cat_rows = [cat[name] for name in names_40]

    pos = {}
    for line in table(lines, "9-43", r"^9\.3\.3\.2\s"):
        t = line.split()
        if t and all(x.isdigit() for x in t) and len(t) in (4, 8):
            for at in range(0, len(t), 4):
                k = int(t[at])
                prove("9-43", k not in pos, f"duplicate pos {k}")
                pos[k] = [int(x) for x in t[at + 1 : at + 4]]
    prove("9-43", sorted(pos) == list(range(63)), "positions not 0..62")
    pos_rows = [pos[i] for i in range(63)]
    prove(
        "9-43", max(r[0] for r in pos_rows) == 14 and max(r[1] for r in pos_rows) == 14, "sig max"
    )
    prove("9-43", max(r[2] for r in pos_rows) == 8, "last max")
    prove("9-43", all(a[2] <= b[2] for a, b in zip(pos_rows, pos_rows[1:])), "last falls")

    lps = {}
    for line in table(lines, "9-44", r"^\s*Table 9-45 – "):
        t = line.split()
        if t and all(x.isdigit() for x in t) and len(t) in (5, 10):
            for at in range(0, len(t), 5):
                state = int(t[at])
                prove("9-44", state not in lps, f"duplicate state {state}")
                lps[state] = [int(x) for x in t[at + 1 : at + 5]]
    prove("9-44", sorted(lps) == list(range(64)), "states not 0..63")
    for s in range(64):
        prove("9-44", lps[s] == sorted(lps[s]), f"state {s} columns fall")
        prove(
            "9-44",
            all(6 <= v <= 240 for v in lps[s]) or (s == 63 and lps[s] == [2, 2, 2, 2]),
            str(s),
        )
    for s in range(1, 63):
        prove("9-44", all(a >= b for a, b in zip(lps[s - 1], lps[s])), f"state {s} rises")
    lps_rows = [lps[s] for s in range(64)]

    trans = {}
    group = {}
    for line in table(lines, "9-45", r"^\s*9\.3\.3\.2\.2\s"):
        t = line.split()
        if t and t[0] in ("pStateIdx", "transIdxLPS", "transIdxMPS"):
            prove("9-45", all(x.isdigit() for x in t[1:]) and len(t) == 17, line)
            group[t[0]] = [int(x) for x in t[1:]]
            if t[0] == "transIdxMPS":
                for state, a, b in zip(
                    group["pStateIdx"], group["transIdxLPS"], group["transIdxMPS"]
                ):
                    prove("9-45", state not in trans, f"duplicate state {state}")
                    trans[state] = (a, b)
                group = {}
    prove("9-45", sorted(trans) == list(range(64)), "states not 0..63")
    for s in range(64):
        a, b = trans[s]
        prove("9-45", b == min(s + 1, 62) or (s == 63 and b == 63), f"mps at {s}")
        prove("9-45", a <= s or s == 0, f"lps at {s}")
    prove("9-45", all(trans[s][0] <= trans[s + 1][0] for s in range(62)), "lps not monotone")
    trans_lps = [trans[s][0] for s in range(64)]
    trans_mps = [trans[s][1] for s in range(64)]

    return [
        "/// Table 9-40: `ctxIdxBlockCatOffset` for `coded_block_flag`,",
        "/// `significant_coeff_flag`, `last_significant_coeff_flag` and",
        "/// `coeff_abs_level_minus1`, by `ctxBlockCat` 0 to 13.",
        f"pub(super) const CTX_IDX_BLOCK_CAT_OFFSET: [[u8; 14]; 4] = {array(cat_rows)};",
        "",
        "/// Table 9-43: for 8x8 blocks (`ctxBlockCat` 5, 9 or 13), `ctxIdxInc` at",
        "/// each scanning position 0 to 62: frame `significant_coeff_flag`, field",
        "/// `significant_coeff_flag` and `last_significant_coeff_flag`.",
        f"pub(super) const CTX_IDX_INC_8X8: [[u8; 3]; 63] = {array(pos_rows)};",
        "",
        "/// Table 9-44: `rangeTabLPS[pStateIdx][qCodIRangeIdx]`.",
        f"pub(super) const RANGE_TAB_LPS: [[u8; 4]; 64] = {array(lps_rows)};",
        "",
        "/// Table 9-45: `transIdxLPS[pStateIdx]`.",
        f"pub(super) const TRANS_IDX_LPS: [u8; 64] = {trans_lps};",
        "",
        "/// Table 9-45: `transIdxMPS[pStateIdx]`.",
        f"pub(super) const TRANS_IDX_MPS: [u8; 64] = {trans_mps};",
    ]


def scan_4x4(lines):
    """Table 8-13: where each entry of a list of 16 goes, as 4 * i + j of c_ij."""
    scans = {"zig-zag": {}, "field": {}}
    idx = None
    for line in table(lines, "8-13", r"^8\.5\.7\s"):
        row = line.split()
        if row[:1] == ["idx"]:
            idx = [int(cell) for cell in row[1:]]
        elif row and row[0] in scans:
            prove(
                "8-13", idx is not None and len(row) - 1 == len(idx), f"{row[0]}: a cell is missing"
            )
            for at, cell in zip(idx, row[1:]):
                c = re.fullmatch(r"c(\d)(\d)", cell)
                prove("8-13", c is not None, f"{row[0]}: {cell}")
                scans[row[0]][at] = 4 * int(c[1]) + int(c[2])
    for name, scan in scans.items():
        every = list(range(16))
        prove("8-13", sorted(scan) == every, f"{name}: not every idx")
        prove("8-13", sorted(scan.values()) == every, f"{name}: not every position once")
    rows = [[scan[at] for at in range(16)] for scan in scans.values()]
    return [
        "/// Table 8-13: for each `idx` of a list of 16, 4 * i + j of the `c[i][j]` it",
        "/// is, by the zig-zag scan and then by the field scan.",
        f"pub(super) const SCAN_4X4: [[u8; 16]; 2] = {array(rows)};",
    ]


def scan_8x8(lines):
    """Table 8-14: zig-zag and field inverse scans for 8x8 blocks."""
    scans = {"zig-zag": {}, "field": {}}
    idx = None
    for line in table(lines, "8-14", r"^8\.5\.8\s"):
        row = line.split()
        if row[:1] == ["idx"]:
            idx = [int(cell) for cell in row[1:]]
        elif row and row[0] in scans:
            prove(
                "8-14", idx is not None and len(row) - 1 == len(idx), f"{row[0]}: a cell is missing"
            )
            for at, cell in zip(idx, row[1:]):
                c = re.fullmatch(r"c(\d)(\d)", cell)
                prove("8-14", c is not None, f"{row[0]}: {cell}")
                scans[row[0]][at] = 8 * int(c[1]) + int(c[2])
    for name, scan in scans.items():
        every = list(range(64))
        prove("8-14", sorted(scan) == every, f"{name}: not every idx")
        prove("8-14", sorted(scan.values()) == every, f"{name}: not every position once")
    rows = [[scan[at] for at in range(64)] for scan in scans.values()]
    return [
        "/// Table 8-14: for each `idx` of a list of 64, 8 * i + j of the `c[i][j]` it",
        "/// is, by the zig-zag scan and then by the field scan.",
        f"pub(super) const SCAN_8X8: [[u8; 64]; 2] = {array(rows)};",
    ]


def joined_columns(rows, header_at):
    """Rows whose narrow cells wrap over lines: a piece belongs to the column
    it stands nearest, and a column's pieces join downward."""
    columns = [[] for _ in header_at]
    for line in rows:
        for piece in re.finditer(r"\S+", line):
            centre = piece.start() + len(piece.group()) / 2
            nearest = min(range(len(header_at)), key=lambda i: abs(header_at[i] - centre))
            columns[nearest].append(piece.group())
    return [int("".join(column)) for column in columns]


def qp_c(lines):
    """Table 8-15, whose two-digit cells are written a digit over a digit."""
    rows = table(lines, "8-15", r"^When the current slice is an SP or SI")
    rows = [line for line in rows if line.strip()]
    prove("8-15", len(rows) == 4, f"{len(rows)} lines")
    first = [piece.start() for piece in re.finditer(r"\S+", rows[0])][2]
    at = [p.start() + 0.5 for p in re.finditer(r"\S+", rows[0]) if p.start() >= first]
    right = [" " * (first - 1) + line[first - 1 :] for line in rows]
    qp_i = joined_columns(right[:2], at)
    qp_c = joined_columns(right[2:], at)
    prove("8-15", qp_i == list(range(30, 52)), "qPI is not 30 to 51")
    steps = all(0 <= b - a <= 1 for a, b in zip(qp_c, qp_c[1:]))
    prove("8-15", qp_c[0] == 29 and steps and qp_c[-1] == 39, "QPC does not rise from 29 to 39")
    return [
        "/// Table 8-15: `QPC` for `qPI` of 30 to 51. Under 30 it is `qPI`.",
        f"pub(super) const QP_C: [u8; 22] = {qp_c};",
    ]


def norm_adjust_4x4(lines):
    """(8-315): the matrix v of normAdjust4x4, which stands in an equation."""
    end = next(i for i, line in enumerate(lines) if line.rstrip().endswith("(8-315)"))
    rows = []
    for line in lines[end - 12 : end + 12]:
        line = re.sub(r"\(\d+-\d+\)\s*$", "", line)
        row = re.sub(r"[\uf000-\uf0ff]|v\s*=|\.", " ", line).split()
        if len(row) == 3 and all(cell.isdigit() for cell in row):
            rows.append([int(cell) for cell in row])
    prove("8-315", len(rows) == 6, f"{len(rows)} rows")
    for lower, higher in zip(rows, rows[1:]):
        grows = all(abs(b / a - 2 ** (1 / 6)) < 0.1 for a, b in zip(lower, higher))
        prove("8-315", grows, "a row is not the row before times the sixth root of two")
    for row in rows:
        norms = abs(row[1] / row[0] - 1.6) < 0.08 and abs(row[2] / row[0] - 1.6**0.5) < 0.08
        prove("8-315", norms, "a row is not in the ratios 1, 8/5 and its root")
    return [
        "/// (8-315): the matrix v of `normAdjust4x4`.",
        f"pub(super) const NORM_ADJUST_4X4: [[u8; 3]; 6] = {array(rows)};",
    ]


def norm_adjust_8x8(lines):
    """(8-318): the matrix v of normAdjust8x8, which stands in an equation."""
    end = next(i for i, line in enumerate(lines) if line.rstrip().endswith("(8-318)"))
    rows = []
    for line in lines[end - 12 : end + 12]:
        line = re.sub(r"\(\d+-\d+\)\s*$", "", line)
        row = re.sub(r"[\uf000-\uf0ff]|v\s*=|\.", " ", line).split()
        if len(row) == 6 and all(cell.isdigit() for cell in row):
            rows.append([int(cell) for cell in row])
    prove("8-318", len(rows) == 6, f"{len(rows)} rows")
    for lower, higher in zip(rows, rows[1:]):
        grows = all(abs(b / a - 2 ** (1 / 6)) < 0.1 for a, b in zip(lower, higher))
        prove("8-318", grows, "a row is not the row before times the sixth root of two")
    return [
        "/// (8-318): the matrix v of `normAdjust8x8`.",
        f"pub(super) const NORM_ADJUST_8X8: [[u8; 6]; 6] = {array(rows)};",
    ]


def level_scale_2(lines):
    """(8-419): the matrix w of LevelScale2 for SP and SI slices."""
    end = next(i for i, line in enumerate(lines) if "(8-419)" in line)
    rows = []
    for line in lines[end - 8 : end + 8]:
        line = re.sub(r"\(\d+-\d+\)\s*$", "", line)
        row = re.sub(r"[\uf000-\uf0ff]|w\s*=", " ", line).split()
        if len(row) == 3 and all(cell.isdigit() for cell in row):
            rows.append([int(cell) for cell in row])
    prove("8-419", len(rows) == 6, f"{len(rows)} rows")
    for higher, lower in zip(rows, rows[1:]):
        falls = all(abs(a / b - 2 ** (1 / 6)) < 0.1 for a, b in zip(higher, lower))
        prove("8-419", falls, "a row is not the next times the sixth root of two")
    for row in rows:
        ratios = abs(row[0] / row[1] - 2.5) < 0.12 and abs(row[0] / row[2] - 2.5**0.5) < 0.08
        prove("8-419", ratios, "a row is not in the inverse norm ratios")
    return [
        "/// (8-419): the matrix w of `LevelScale2`.",
        f"pub(super) const LEVEL_SCALE_2: [[u16; 3]; 6] = {array(rows)};",
    ]


def deblocking_thresholds(lines):
    """Tables 8-16 and 8-17."""

    def rows(number, stop, labels):
        found = {label: {} for label in labels}
        index = None
        for line in table(lines, number, stop):
            line = line.replace("\uf061", "α").replace("\uf062", "β").strip()
            row = line.split()
            if len(row) == 26 and all(cell.isdigit() for cell in row):
                index = [int(cell) for cell in row]
            for label in labels:
                if line.startswith(label):
                    values = [int(cell) for cell in line[len(label) :].split()]
                    prove(
                        number,
                        index is not None and len(values) == 26,
                        f"{label}: a cell is missing",
                    )
                    found[label].update(zip(index, values))
        ordered = []
        for label, values in found.items():
            prove(number, sorted(values) == list(range(52)), f"{label}: not every index")
            ordered.append([values[at] for at in range(52)])
            prove(number, ordered[-1] == sorted(ordered[-1]), f"{label} falls")
        return ordered

    alpha, beta = rows("8-16", r"^8\.7\.2\.3\s", ["α′", "β′"])
    t_c0 = rows("8-17", r"^The threshold variables ap and aq", ["bS = 1", "bS = 2", "bS = 3"])
    rises = all(a <= b <= c for a, b, c in zip(*t_c0))
    prove("8-17", rises, "t′C0 falls as bS rises")
    return [
        "/// Table 8-16: α′ for each `indexA`.",
        f"pub(super) const ALPHA: [u8; 52] = {alpha};",
        "",
        "/// Table 8-16: β′ for each `indexB`.",
        f"pub(super) const BETA: [u8; 52] = {beta};",
        "",
        "/// Table 8-17: t′C0 for `bS` of 1, 2 and 3, for each `indexA`.",
        f"pub(super) const T_C0: [[u8; 52]; 3] = {array(t_c0)};",
    ]


def level_limits(lines):
    """Table A-1. A level is named by ten times its number, and level 1b by 9."""
    levels = []
    for line in table(lines, "A-1", r"^Levels with non-integer"):
        row = cells(line)
        if len(row) != 9 or not re.fullmatch(r"\d(\.\d)?b?", row[0]):
            continue
        name = 9 if row[0] == "1b" else round(float(row[0]) * 10)
        limits = [0 if cell == "-" else int(cell.replace(" ", "")) for cell in row[1:]]
        levels.append([name, *limits])
    prove("A-1", len(levels) == 20, f"{len(levels)} levels")
    names = [level[0] for level in levels]
    prove("A-1", names[:2] == [10, 9], "levels 1 and 1b do not lead")
    prove("A-1", names[2:] == sorted(set(names[2:])), "the levels do not rise")
    for lower, higher in zip(levels, levels[1:]):
        rises = all(a <= b for a, b in zip(lower[1:6], higher[1:6]))
        prove("A-1", rises, f"a limit falls from level {lower[0]} to {higher[0]}")
        prove("A-1", lower[6] <= higher[6], "MaxVmvR falls")
    prove("A-1", all(0 < limit for level in levels for limit in level[1:8]), "a limit is missing")
    prove("A-1", all(level[2] <= level[3] for level in levels), "MaxDpbMbs is under MaxFS")
    rows = ", ".join("[" + ", ".join(map(str, level)) + "]" for level in levels)
    return [
        "/// Table A-1: for each level, from the lowest, ten times its level number (9",
        "/// for level 1b), then `MaxMBPS`, `MaxFS`, `MaxDpbMbs`, `MaxBR`, `MaxCPB`,",
        "/// `MaxVmvR`, `MinCR` and `MaxMvsPer2Mb`, which is 0 where there is no limit.",
        f"pub(super) const LEVEL_LIMITS: [[u32; 9]; {len(levels)}] = [{rows}];",
    ]


TABLES = [
    default_scaling_lists,
    intra_16x16,
    inter,
    scan_4x4,
    scan_8x8,
    qp_c,
    norm_adjust_4x4,
    norm_adjust_8x8,
    level_scale_2,
    deblocking_thresholds,
    coded_block_pattern,
    cavlc,
    cabac_init,
    cabac_tables,
    level_limits,
]


def generate(lines, pin):
    source = [
        "//! Tables of the specification.",
        "//!",
        "//! Generated mechanically from Recommendation ITU-T H.264, edition",
        f"//! {pin['version']} (`{pin['name']}`), by `tools/extract-h264/extract.py`.",
        "",
        "use super::cavlc::Code;",
    ]
    for read in TABLES:
        source += ["", *read(lines)]
    proc = subprocess.run(
        ["rustfmt", "--edition", "2024"],
        input="\n".join(source) + "\n",
        check=True,
        capture_output=True,
        text=True,
    )
    return proc.stdout


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--spec", type=pathlib.Path, required=True, help="the pinned H.264 PDF")
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()

    root = pathlib.Path(__file__).resolve().parent.parent.parent
    pin = tomllib.loads((root / "codec" / "h264-spec.toml").read_text())
    content = generate(body(args.spec), pin)
    out = root / OUTPUT
    if not args.check:
        out.write_text(content)
        print(f"wrote {OUTPUT}")
    elif not out.exists() or out.read_text() != content:
        print(f"out of date: {OUTPUT}", file=sys.stderr)
        return 1
    else:
        print(f"verified {OUTPUT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
