"""The cases a run of the suite expects to fail, kept as a short list.

    expect.py expand LIST CASELIST...           the list as deqp-runner's baseline
    expect.py tighten LIST RESULTS CASELIST...  rewrite the list by a run's results

A line of the list is a case, or a group and `.*` for every case under it,
and then `,Status` where the case does not end in `Fail`. A group says that
each case under it that runs fails: one that skips is none of its business.

Tightening only ever takes cases out. A case the run saw pass leaves the
list, and what is left is written as the fewest groups that hold every case
still expected to fail and none that passed or that the list did not hold. A
group may grow over cases the run saw skip, so a whole run packs the list
furthest; a case a run did not reach stays as it was.
"""

import pathlib
import sys


def read(path):
    """The list: each pattern's status."""
    expected = {}
    for line in pathlib.Path(path).read_text().splitlines():
        pattern, _, status = line.strip().partition(",")
        if pattern:
            expected[pattern] = status or "Fail"
    return expected


def groups(name):
    """The groups a case is under, widest first."""
    at = name.find(".")
    while at != -1:
        yield name[:at]
        at = name.find(".", at + 1)


def status(expected, name):
    if name in expected:
        return expected[name]
    return next((expected[g + ".*"] for g in groups(name) if g + ".*" in expected), None)


def cases(caselists):
    for path in caselists:
        for line in pathlib.Path(path).read_text().splitlines():
            if line := line.strip():
                yield line


def expand(expected, caselists):
    for name in cases(caselists):
        if found := status(expected, name):
            print(f"{name},{found}")


def tighten(path, results, caselists):
    expected = read(path)
    ran = {}
    for line in pathlib.Path(results).read_text().splitlines():
        name, result = line.split(",")[:2]
        ran[name] = result.removeprefix("UnexpectedImprovement(").removesuffix(")")
    # Cases that end some other way than `Fail` stay as they are written.
    kept = {p: s for p, s in expected.items() if s != "Fail" and ran.get(p) != "Pass"}
    # Under each group: how many cases must stay expected, and how many must not be.
    must, never = {}, {}
    names = []
    for name in cases(caselists):
        result = ran.get(name)
        if result in ("Skip", "Flake", "KnownFlake") or name in kept:
            continue
        held = status(expected, name) is not None and result != "Pass"
        if held:
            names.append(name)
        count = must if held else never
        for group in groups(name):
            count[group] = count.get(group, 0) + 1
    out, written = [], set()
    for name in names:
        whole = next((g for g in groups(name) if g not in never), None)
        line = name if whole is None else whole + ".*"
        if line not in written:
            written.add(line)
            out.append(line)
    out += [f"{p},{s}" for p, s in kept.items()]
    pathlib.Path(path).write_text("".join(line + "\n" for line in out))
    print(
        f"{len(names)} cases expected to fail, in {len(out)} lines where there were {len(expected)}"
    )


def main():
    match sys.argv[1:]:
        case ["expand", path, *caselists] if caselists:
            expand(read(path), caselists)
        case ["tighten", path, results, *caselists] if caselists:
            tighten(path, results, caselists)
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main()
