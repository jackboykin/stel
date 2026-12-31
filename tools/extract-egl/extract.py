#!/usr/bin/env python3
"""Extract EGL's enumerants and commands from a pinned egl.xml."""

import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))

import extracted
import khronos

OUTPUT = "gl/src/egl_defs.rs"


def generate(source, pin, _manifest):
    doc = "EGL's enumerants and commands."
    xml = source / "api/egl.xml"
    return {OUTPUT: khronos.generate(doc, xml, OUTPUT, pin, "egl", (), "i32")}


if __name__ == "__main__":
    sys.exit(extracted.door("--registry", "EGL-Registry's tree", __file__, generate))
