"""The registries of OpenGL ES and EGL, which are written alike, as rows of
Rust: the enumerants and commands the code names, and the names of every
command of a version."""

import re
import xml.etree.ElementTree as ET

import extracted

SCALARS = {
    "void": "c_void",
    "GLvoid": "c_void",
    "char": "c_char",
    "GLchar": "c_char",
    "GLboolean": "u8",
    "GLbyte": "i8",
    "GLubyte": "u8",
    "GLshort": "i16",
    "GLushort": "u16",
    "GLint": "i32",
    "GLsizei": "i32",
    "GLfixed": "i32",
    "GLenum": "u32",
    "GLbitfield": "u32",
    "GLuint": "u32",
    "GLfloat": "f32",
    "GLint64": "i64",
    "GLuint64": "u64",
    "GLintptr": "isize",
    "GLsizeiptr": "isize",
    "EGLBoolean": "u32",
    "EGLenum": "u32",
    "EGLint": "i32",
    "EGLAttrib": "isize",
    "EGLAttribKHR": "isize",
    "EGLTime": "u64",
    "EGLTimeKHR": "u64",
    "EGLuint64KHR": "u64",
    "EGLnsecsANDROID": "i64",
}


def rust(words):
    """A C type, its declarator's name taken off, as Rust spells it. What is
    no scalar is a handle, or a function, and either is an address."""
    base, *stars = re.sub(r"\s+", " ", words).strip().split("*")
    names = base.split()
    const = "const" in names
    ty = SCALARS.get([n for n in names if n not in ("const", "struct")][0], "*mut c_void")
    for after in stars:
        ty = f"*{'const' if const else 'mut'} {ty}"
        const = "const" in after
    return ty


def declared(el):
    """A declaration's type, and the name it declares."""
    name = el.find("name").text
    words = "".join(el.itertext())
    return rust(words[: words.rindex(name)]), name


def value(text):
    cast = re.fullmatch(r"EGL_CAST\(\w+,(-?\w+)\)", text)
    v = int(cast[1] if cast else text, 0)
    return f"{v:#x}" if v >= 0 else str(v)


def offers(version, names):
    """A macro that gives another every command's name, for one that is not
    built to say so."""
    return [
        "",
        f"/// Gives `$to` the name of every command of {version}.",
        "macro_rules! commands {",
        f"    ($to:ident) => {{ $to! {{ {' '.join(names)} }} }};",
        "}",
        "pub(crate) use commands;",
    ]


def generate(doc, source, output, pin, api, versions, scalar):
    """`output` from the registry at `source`: what the tree asks of it."""
    root = ET.parse(source).getroot()
    consts = {
        e.get("name"): (scalar, value(e.get("value")))
        for e in root.iter("enum")
        if e.get("value") and e.get("api") in (None, api)
    }
    commands = {}
    for c in root.findall("commands/command"):
        ret, name = declared(c.find("proto"))
        params = ", ".join(declared(p)[0] for p in c.findall("param"))
        to = "" if ret == "c_void" else f" -> {ret}"
        commands[name] = f"({params}){to}"
    code = "\n".join(text for file, text in extracted.sources().items() if file != output)
    named = set(re.findall(r"\bPFN_(\w+)", code))
    typed = [n for n in commands if n in named]
    offered = [
        c.get("name")
        for f in root.iter("feature")
        if f.get("api") == api and f.get("name") in versions
        for c in f.iter("command")
    ]
    uses = [t for t in ("c_char", "c_void") if any(t in commands[n] for n in typed)]
    made = f"{pin['repo'].rsplit('/', 1)[1][:-4]} at {pin['commit'][:12]}."
    return "\n".join(
        [
            *extracted.head(doc, made),
            "#![allow(non_camel_case_types, non_upper_case_globals)]",
            "",
            f"use core::ffi::{{{', '.join(uses)}}};",
            "",
            *extracted.written(output, consts),
            "",
            "functions! {",
            *(f"    PFN_{n}{commands[n]};" for n in typed),
            "}",
            *(offers(versions[-1], dict.fromkeys(offered)) if offered else []),
            "",
        ]
    )
