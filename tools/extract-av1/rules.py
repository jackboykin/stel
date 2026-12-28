"""Tables of the AV1 specification that follow from a rule.

Each is read from the text like any other, and what the rule gives is held
against it entry by entry, at every place the decoder reaches. The crate then
has the rule, and of the table what the rule needs.
"""

SIZES = 19


def holds(name, true):
    if not true:
        raise SystemExit(f"{name}: the rule does not give the printed table")


def quantizer_matrix(table):
    """9.5.2: the fundamental matrices, 32x32 and 16x32, hold the rest. The
    32x32 is the same read by row or by column, and so kept to its diagonal,
    and the 32x16 is the 16x32 turned."""
    printed, offsets = table("Quantizer_Matrix"), table("Qm_Offset")
    widths, heights = table("Tx_Width_Log2"), table("Tx_Height_Log2")
    at32 = offsets[widths.index(5)]
    at16x32 = offsets[next(s for s in range(SIZES) if (widths[s], heights[s]) == (4, 5))]
    square, tall = [], []
    for level in printed:
        square.append(
            [[p[at32 + 32 * y + x] for y in range(32) for x in range(y + 1)] for p in level]
        )
        tall.append([p[at16x32 : at16x32 + 512] for p in level])

    def rule(level, plane, w, h, x, y):
        if w > h:
            w, h, x, y = h, w, y, x
        across, down = (32 if w == h else 16) // w, 32 // h
        x = across * x + (across + 1) // 2 - 1
        y = down * y + (down + 1) // 2 - 1
        if w < h:
            return tall[level][plane][16 * y + x]
        near, far = min(x, y), max(x, y)
        return square[level][plane][far * (far + 1) // 2 + near]

    for size in range(SIZES):
        w, h = 1 << min(widths[size], 5), 1 << min(heights[size], 5)
        for level in range(len(printed)):
            for plane in range(2):
                part = printed[level][plane][offsets[size] :][: w * h]
                given = [rule(level, plane, w, h, x, y) for y in range(h) for x in range(w)]
                holds("Quantizer_Matrix", part == given)
    fnv = 0xCBF29CE484222325
    for entry in (entry for level in printed for plane in level for entry in plane):
        fnv = (fnv ^ entry) * 0x100000001B3 % (1 << 64)
    return {
        "QUANTIZER_MATRIX_32X32": ("u8", square),
        "QUANTIZER_MATRIX_16X32": ("u8", tall),
        "QUANTIZER_MATRIX_FNV": ("u64", fnv),
    }


def scans(table):
    """`Mrow_Scan` counts, `Mcol_Scan` goes column by column, and `Default_Scan`
    diagonal by diagonal: down each where the block is tall, up where it is
    wide, and by turns where it is square."""
    for h, w in (
        (h, w) for h in (4, 8, 16, 32) for w in (4, 8, 16, 32) if max(w, h) <= 4 * min(w, h)
    ):
        ways = [
            sorted(
                ((x + y, y if w < h or w == h and (x + y) % 2 else -y), w * y + x)
                for y in range(h)
                for x in range(w)
            )
        ]
        holds("Default_Scan", table(f"Default_Scan_{w}x{h}") == [at for _, at in ways[0]])
        if max(w, h) <= 16:
            holds("Mrow_Scan", table(f"Mrow_Scan_{w}x{h}") == list(range(w * h)))
            holds(
                "Mcol_Scan",
                table(f"Mcol_Scan_{w}x{h}") == [w * y + x for x in range(w) for y in range(h)],
            )
    return {}


def div_lut(table):
    """`Div_Lut[ i ]` is 1 << 22 over 256 + i, rounded."""
    given = [((1 << 22) + (256 + i) // 2) // (256 + i) for i in range(257)]
    holds("Div_Lut", table("Div_Lut") == given)
    return {}


def coeff_base_ctx_offset(table):
    """`Coeff_Base_Ctx_Offset` depends on whether a block is tall, square or wide."""
    printed, widths, heights = (
        table(name) for name in ("Coeff_Base_Ctx_Offset", "Tx_Width_Log2", "Tx_Height_Log2")
    )
    shapes = [(w > h) - (w < h) + 1 for w, h in zip(widths, heights)]
    kept = [
        printed[next(s for s in range(SIZES) if (widths[s], heights[s]) == size)]
        for size in ((3, 4), (3, 3), (4, 3))
    ]
    for size, shape in enumerate(shapes):
        reach = [
            (y, x)
            for y in range(min(5, 1 << heights[size]))
            for x in range(min(5, 1 << widths[size]))
        ]
        holds(
            "Coeff_Base_Ctx_Offset", all(printed[size][y][x] == kept[shape][y][x] for y, x in reach)
        )
    return {"COEFF_BASE_CTX_OFFSET": ("usize", kept)}
