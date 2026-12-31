#!/usr/bin/env python3
"""Extract OpenGL ES's enumerants and commands from a pinned gl.xml."""

import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))

import extracted
import khronos

OUTPUT = "gl/src/gl_defs.rs"


def generate(source, pin, _manifest):
    doc = "OpenGL ES's enumerants and commands."
    versions = ("GL_ES_VERSION_2_0", "GL_ES_VERSION_3_0")
    xml = source / "xml/gl.xml"
    return {OUTPUT: khronos.generate(doc, xml, OUTPUT, pin, "gles2", versions, "u32")}


if __name__ == "__main__":
    sys.exit(extracted.door("--registry", "OpenGL-Registry's tree", __file__, generate))
