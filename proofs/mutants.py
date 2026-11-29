"""Sends every mutant of the proved functions through the proofs.

The functions are those `.cargo/mutants.toml` hands to the proofs, by the
exclusions that name a function's owner (`Type::`). Each mutant is applied to a
scratch checkout of HEAD at `dir`, which goes when the run ends, extracted and
built: the proofs must refuse it. One they accept, or one that cannot be applied or extracted, fails the run.

    python3 -I proofs/mutants.py dir [pattern]

A pattern narrows the run to the mutants whose names it matches.
"""

import json
import re
import subprocess
import sys
import tomllib
from pathlib import Path

root = Path(__file__).resolve().parent.parent
scratch = Path(sys.argv[1]).resolve()
narrow = sys.argv[2] if len(sys.argv) > 2 else ""
owners = [
    p for p in tomllib.loads((root / ".cargo/mutants.toml").read_text())["exclude_re"] if "::" in p
]


def run(cmd, cwd, **kw):
    return subprocess.run(cmd, check=False, cwd=cwd, capture_output=True, text=True, **kw)


listing = run(
    ["cargo", "mutants", "--no-config", "--list", "--json", "--diff", "--package", "stel-core"],
    root,
)
mutants = [
    m
    for m in json.loads(listing.stdout)
    if any(re.search(o, m["name"]) for o in owners) and re.search(narrow, m["name"])
]
run(["git", "worktree", "add", "--detach", "--force", str(scratch), "HEAD"], root)
# The scratch checkout borrows this one's lake packages, mathlib's 7 GB among them.
(scratch / "proofs/.lake").mkdir()
(scratch / "proofs/.lake/packages").symlink_to(root / "proofs/.lake/packages")
bad = 0
for m in mutants:
    run(["git", "checkout", "-q", "--", "core", "proofs"], scratch)
    lines = m["diff"].split("\n")
    lines[1] = "+++ " + lines[0][4:]
    if run(["patch", "-s", "-p0"], scratch, input="\n".join(lines) + "\n").returncode:
        verdict = "not applied"
    elif run(["cargo", "check", "-q", "-p", "stel-core"], scratch).returncode:
        verdict = "unviable"
    elif run(["proofs/extract.sh"], scratch).returncode:
        verdict = "not extracted"
    elif run(["proofs/build.sh"], scratch).returncode:
        verdict = "refused"
    else:
        verdict = "ACCEPTED"
    bad |= verdict not in ("refused", "unviable")
    print(f"{verdict:14} {m['name']}", flush=True)
run(["git", "worktree", "remove", "--force", str(scratch)], root)
sys.exit(bad)
