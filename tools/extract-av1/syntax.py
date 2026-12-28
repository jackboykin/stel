"""The syntax structures of the AV1 specification, compiled to Rust.

Section 5 is a program: every function a stream is read by, with what each
element is and what follows from it. It is read here as a grammar of its own
and written out as methods of `Syntax`. What the specification keeps between
functions is a field of the struct whose root function sets it first, named
as printed but in snake case; what one function keeps to itself is a local.

A handwritten `check_<name>` in the crate is called after the element or the
function of that name: the conformance rules, which the text gives in prose.
"""

import re
from collections import defaultdict

TOKEN = re.compile(
    r"\s*(0x[0-9a-fA-F]+|\d+|[A-Za-z_]\w*|&&|\|\||[=!<>]=|<<|>>|\+\+|--|[-+*/%&|^]="
    r"|[-+*/%&|^~!<>=?:(){}\[\],;])"
)
DESCRIPTOR = re.compile(
    r"\s{2,}((?:f|su|ns|le|L|S|NS)\([^()]*(?:\([^()]*\))?[^()]*\)|uvlc\(\)|leb128\(\))\s*$"
)
FURNITURE = re.compile(r"\s*Section: .*Page|\f?\s*AV1 Bitstream & Decoding Process Spec")
BINARY = [
    ["||"],
    ["&&"],
    ["|"],
    ["^"],
    ["&"],
    ["==", "!="],
    ["<", ">", "<=", ">="],
    ["<<", ">>"],
    ["+", "-"],
    ["*", "/", "%"],
]
COMPARES = {"==", "!=", "<", ">", "<=", ">=", "&&", "||"}


def tokens(lines):
    # A descriptor too long for its column spans three lines, with the element
    # on the middle one.
    text = re.sub(
        r"\n {40,}(f\(\w+)\n(.*?) {2,}(\+)\n {40,}(\w+\))(?=\n)",
        r"\n\2  \1 \3 \4",
        "\n".join(lines),
    )
    for line in text.split("\n"):
        found = DESCRIPTOR.search(line)
        code = re.sub(r"/\*.*?\*/", "", line[: found.start()] if found else line).rstrip()
        at = 0
        while at < len(code):
            token = TOKEN.match(code, at)
            if not token:
                raise SystemExit(f"cannot read {code[at:]!r}")
            yield token[1]
            at = token.end()
        # A `return` that ends its line returns nothing, whatever follows it.
        if code.strip() == "return":
            yield ";"
        if found:
            yield "@" + found[1]


class Parser:
    """Statements and expressions, as tuples that begin with what they are."""

    def __init__(self, stream):
        self.tokens = [*stream, ""]
        self.at = 0

    def peek(self):
        return self.tokens[self.at]

    def take(self, want=None):
        token = self.tokens[self.at]
        if want and token != want:
            raise SystemExit(f"wanted {want!r} at {self.tokens[max(0, self.at - 6) : self.at + 6]}")
        self.at += 1
        return token

    def has(self, token):
        found = self.peek() == token
        self.at += found
        return found

    def expression(self):
        test = self.binary(0)
        if not self.has("?"):
            return test
        yes = self.expression()
        self.take(":")
        return ("?", test, yes, self.expression())

    def binary(self, level):
        if level == len(BINARY):
            return self.unary()
        left = self.binary(level + 1)
        while self.peek() in BINARY[level]:
            left = ("bin", self.take(), left, self.binary(level + 1))
        return left

    def unary(self):
        if self.peek() in ("-", "!", "~"):
            return ("un", self.take(), self.unary())
        if self.has("("):
            inner = self.expression()
            self.take(")")
            return inner
        token = self.take()
        if token[0].isdigit():
            return ("num", int(token, 0))
        return ("call", token, self.arguments()) if self.has("(") else self.place(token)

    def arguments(self):
        found = []
        while not self.has(")"):
            found.append(self.expression())
            self.has(",")
        return found

    def place(self, name):
        index = []
        while self.has("["):
            index.append(self.expression())
            self.take("]")
        return ("var", name, index)

    def block(self):
        if not self.has("{"):
            return [self.statement()]
        found = []
        while not self.has("}"):
            found.append(self.statement())
        return found

    def test(self):
        self.take("(")
        test = self.expression()
        self.take(")")
        return test

    def simple(self):
        name = self.take()
        if self.has("("):
            return ("do", name, self.arguments())
        place = self.place(name)
        op = self.take()
        if op[:1] == "@":
            return ("read", place, Parser(tokens([op[1:]])).expression())
        if op in ("++", "--"):
            return ("set", place, ("bin", op[0], place, ("num", 1)))
        if op == "=":
            return ("set", place, self.expression())
        if len(op) == 2 and op[1] == "=":
            return ("set", place, ("bin", op[0], place, self.expression()))
        raise SystemExit(f"no statement begins {name} {op}")

    def statement(self):
        if self.peek() == "{":
            return ("block", self.block())
        if self.has("if"):
            test, then = self.test(), self.block()
            return ("if", test, then, self.block() if self.has("else") else [])
        if self.has("for"):
            self.take("(")
            first = self.simple()
            self.take(";")
            test = self.expression()
            self.take(";")
            step = self.simple()
            self.take(")")
            return ("for", first, test, step, self.block())
        if self.has("while"):
            return ("while", self.test(), self.block())
        if self.has("break"):
            return ("break",)
        if self.has("return"):
            return ("return", None if self.has(";") else self.expression())
        return self.simple()


def functions(text):
    """Every function of section 5, as {name: (section, parameters, body)}."""
    lines = text.split("\n")
    first, last = (
        max(i for i, line in enumerate(lines) if line.startswith(title))
        for title in ("5.1. General", "6.1. General")
    )
    found, name = {}, None
    for line in lines[first:last]:
        if FURNITURE.match(line):
            continue
        if title := re.match(r"(5\.[\d.]+)\. ", line):
            section = title[1]
        if name is None:
            if head := re.match(r"^ (\w+)\s*\((.*?)\) \{(\s+Type)?\s*$", line):
                name, body = head[1], ["{"]
                found[name] = (section, head[2].replace(",", " ").split(), body)
        else:
            body.append(line)
            if line.startswith(" }"):
                name = None
    return found


def walk(node):
    if isinstance(node, tuple):
        yield node
    if isinstance(node, (tuple, list)):
        for part in node:
            yield from walk(part)


def snake(name):
    name = re.sub(r"(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])", "_", name).lower()
    return {"type": "kind", "ref": "ref_frame"}.get(name, name)


def bare(code):
    """An expression without the parentheses around the whole of it."""
    depth = 0
    for at, char in enumerate(code):
        depth += (char == "(") - (char == ")")
        if depth == 0:
            return code[1:-1] if at == len(code) - 1 and code[0] == "(" else code
    return code


def mentions(node, name):
    return any(n[0] == "var" and n[1] == name for n in walk(node))


def flow(node, name):
    """Whether a statement, or a list of them, may read `name` before setting
    it; whether it always sets it; and how often it may."""
    if isinstance(node, list):
        reads, always, times = False, False, 0
        for part in node:
            first, sets, more = flow(part, name)
            reads |= first and not always
            always |= sets
            times += more
        return reads, always, times
    if node[0] in ("set", "read"):
        _, place, value = node
        whole = place == ("var", name, [])
        return mentions([place[2], value], name), whole, int(place[1] == name)
    if node[0] == "if":
        then, rest = flow(node[2], name), flow(node[3], name)
        reads = mentions(node[1], name) or then[0] or rest[0]
        return reads, then[1] and rest[1], max(then[2], rest[2])
    if node[0] == "while":
        reads, _, times = flow(node[2], name)
        return reads or mentions(node[1], name), False, 2 * times
    if node[0] == "for":
        _, first, test, step, body = node
        reads, always, times = flow(first, name)
        turn = flow(("while", test, [*body, step]), name)
        return reads or turn[0] and not always, always, times + turn[2]
    return mentions(node, name), False, 0


class Compiler:
    def __init__(self, text, manifest, crate):
        self.text = functions(text)
        self.manifest = manifest
        self.checks = set(re.findall(r"fn (check_\w+)", crate))
        self.shape = manifest["arrays"]
        self.parsed, self.owner, self.functions = {}, {}, []
        for struct, root in manifest["roots"].items():
            mine = self.reach(root)
            for name in mine:
                for node in walk(self.parsed[name][2]):
                    if node[0] in ("set", "read") and self.is_field(node[1][1], name):
                        self.owner.setdefault(node[1][1], struct)
        for name in self.functions:
            for node in walk(self.parsed[name][2]):
                if node[0] == "var" and self.is_field(node[1], name):
                    self.owner.setdefault(node[1], struct)
        self.infer()
        self.constants, self.tables = set(), set()

    def reach(self, name):
        """`name` and what it calls that no earlier root has reached."""
        if name in self.parsed or name not in self.text or name in self.manifest["prose"]:
            return []
        section, parameters, lines = self.text[name]
        body = self.tidy(Parser(tokens(lines)).block())
        self.parsed[name] = (section, parameters, body)
        self.functions.append(name)
        found = [name]
        for node in walk(body):
            if node[0] in ("call", "do"):
                found += self.reach(node[1])
        return found

    def tidy(self, statements):
        """The statements without the calls made elsewhere, and what that empties."""
        found = []
        for node in statements:
            if node[0] == "block":
                found += self.tidy(node[1])
            elif node[0] in ("for", "while"):
                found.append((*node[:-1], self.tidy(node[-1])))
            elif node[0] == "if":
                test, then, rest = node[1], self.tidy(node[2]), self.tidy(node[3])
                if not then:
                    test, then, rest = ("un", "!", test), rest, []
                if len(then) == 1 and then[0][0] == "if" and not (rest or then[0][3]):
                    test, then = ("bin", "&&", test, then[0][1]), then[0][2]
                arms = [[n[:2] for n in arm] for arm in (then, rest)]
                if arms[0] == arms[1] and [n[0] for n in then] == ["set"]:
                    found.append((*then[0][:2], ("?", test, then[0][2], rest[0][2])))
                elif then:
                    found.append(("if", test, then, rest))
            elif node[0] != "do" or node[1] not in self.manifest["later"]:
                found.append(node)
        return found

    def is_constant(self, name):
        return name == name.upper()

    def is_slot(self, name):
        return name in self.manifest["slots"]

    def is_field(self, name, function):
        known = self.is_constant(name) or self.is_slot(name) or self.is_table(name)
        if known or name in self.parsed[function][1]:
            return False
        return "_" in name or name[0].isupper() or name in self.shape

    def is_table(self, name):
        """A constant lookup table: its words begin with capitals."""
        return re.fullmatch(r"[A-Z][a-z0-9]*(_[A-Z0-9][A-Za-z0-9]*)+", name) is not None

    def infer(self):
        """The type of every field: a flag, or an i32, or the u32 of an element
        that may take 32 bits and that no expression reads."""
        reads, sets, used = defaultdict(list), defaultdict(list), set()
        for name in self.functions:
            for node in walk(self.parsed[name][2]):
                if node[0] == "read":
                    reads[node[1][1]].append(node[2])
                elif node[0] == "set":
                    sets[node[1][1]].append(node[2])
                elif node[0] not in ("var", "num", "break"):
                    used |= {n[1] for n in walk(node) if n[0] == "var"}
        written = {n for n in self.owner if not sets[n]}
        self.kind = {n: "bool" for n in self.owner if reads[n] or sets[n]}
        self.returns = {
            f: any(n[0] == "return" and n[1] for n in walk(self.parsed[f][2]))
            for f in self.functions
        }
        flags = None
        while flags != len(self.kind):
            flags = len(self.kind)
            for name in list(self.kind):
                plain = all(self.is_flag(read) for read in reads[name])
                if not plain or not all(self.is_bit(value) for value in sets[name]):
                    del self.kind[name]
        for name in written - set(self.kind):
            wide = any(r[1] == "uvlc" or r[2] and r[2][0] == ("num", 32) for r in reads[name])
            if wide:
                self.kind[name] = "u32"
        self.kind |= {n: "bool" for n in self.manifest["flags"] if n in self.owner}

    def is_flag(self, read):
        return read[1:] == ("f", [("num", 1)])

    def is_bit(self, value):
        return value in (("num", 0), ("num", 1)) or self.is_bool(value)

    def is_bool(self, node):
        if node[0] == "bin":
            return node[1] in COMPARES
        if node[0] == "un":
            return node[1] == "!"
        if node[0] == "?":
            return self.is_bit(node[2]) and self.is_bit(node[3])
        return node[0] == "var" and self.type(node) == "bool"

    def type(self, place):
        if self.is_slot(place[1]):
            return "bool" if place[1] == "RefValid" else "i32"
        return self.kind.get(place[1], "i32")

    def index(self, node):
        return str(node[1]) if node[0] == "num" else f"{self.number(node)} as usize"

    def place(self, node):
        _, name, index = node
        at = "".join(f"[{self.index(i)}]" for i in index)
        if name in self.owner:
            return self.manifest["paths"][self.owner[name]] + self.field(name) + at
        if self.is_slot(name):
            return f"self.refs.slots{at}.{self.manifest['slots'][name]}"
        if self.is_table(name):
            self.tables.add(name.upper())
            return name.upper() + at
        if self.is_constant(name):
            self.constants.add(name)
            return name
        return snake(name) + at

    def field(self, name):
        return self.manifest["renamed"].get(name) or snake(name)

    def number(self, node):
        """An expression as an i32."""
        kind = node[0]
        if kind == "num":
            return str(node[1])
        if self.is_bool(node):
            return f"i32::from({bare(self.truth(node))})"
        if kind == "var":
            return self.place(node)
        if kind == "call":
            return self.call(node)
        if kind == "un":
            return f"(-{self.number(node[2])})"
        if kind == "?":
            test, yes, no = bare(self.truth(node[1])), *(bare(self.number(n)) for n in node[2:])
            return f"(if {test} {{ {yes} }} else {{ {no} }})"
        return f"({self.number(node[2])} {node[1]} {self.number(node[3])})"

    def truth(self, node):
        """An expression as a bool."""
        if not self.is_bool(node):
            return f"({self.number(node)} != 0)"
        if node[0] == "var":
            return self.place(node)
        if node[0] == "un":
            return f"(!{self.truth(node[2])})"
        if node[0] == "?":
            _, test, yes, no = node
            if yes == ("num", 0):
                test, yes, no = ("un", "!", test), no, yes
            if no != ("num", 0):
                raise SystemExit("a flag set from two others")
            return self.truth(test if yes == ("num", 1) else ("bin", "&&", test, yes))
        _, op, left, right = node
        if op in ("&&", "||"):
            same = left[:2] == ("bin", op)
            first = bare(self.truth(left)) if same else self.truth(left)
            return f"({first} {op} {self.truth(right)})"
        if self.is_bool(left) and right in (("num", 0), ("num", 1)) and op in ("==", "!="):
            same = (op == "==") == (right[1] == 1)
            return self.truth(left) if same else f"(!{self.truth(left)})"
        return f"({self.number(left)} {op} {self.number(right)})"

    def call(self, node):
        _, name, arguments = node
        given = [bare(self.number(a)) for a in arguments]
        if name in ("Min", "Max"):
            return f"{self.number(arguments[0])}.{name.lower()}({given[1]})"
        if name == "Clip3":
            return f"{self.number(arguments[2])}.clamp({given[0]}, {given[1]})"
        return f"self.{snake(name)}({', '.join(given)})?"

    def check(self, name, index=()):
        if f"check_{snake(name)}" not in self.checks:
            return ""
        return f"\nself.check_{snake(name)}({', '.join(bare(self.number(i)) for i in index)})?;"

    def body(self, statements, locals_=(), last=False):
        """The statements, each local declared where its value begins: at the
        first that needs none from before, or inside that where it is alone."""
        starts = defaultdict(list)
        for name in locals_:
            said = [at for at, node in enumerate(statements) if mentions(node, name)]
            for at in said:
                if at == said[0] or not flow(statements[at:], name)[0]:
                    starts[at].append(name)
        code = []
        for at, node in enumerate(statements):
            inner = []
            for name in starts[at]:
                end = min((i for i in starts if i > at and name in starts[i]), default=None)
                if not mentions(statements[at + 1 : end], name) and self.holds(node, name):
                    inner.append(name)
                else:
                    code.append(self.declare(name, statements[at:end]))
            line = self.statement(node, inner, last and at == len(statements) - 1)
            if code and code[-1].endswith("="):
                line = code.pop() + line.split("=", 1)[1]
            code.append(line)
        return "\n".join(code)

    def holds(self, node, name):
        """Whether one block inside a statement holds all that is said of `name`."""
        if node[0] == "if":
            _, test, then, rest = node
            if mentions(test, name) or mentions(then, name) and mentions(rest, name):
                return False
            chained = len(rest) == 1 and rest[0][0] == "if" and mentions(rest, name)
            return self.holds(rest[0], name) if chained else True
        if node[0] in ("for", "while"):
            return not mentions(node[1:-1], name) and not flow(node[-1], name)[0]
        return False

    def declare(self, name, statements):
        """`let`, left for the statement that follows to end where that sets it."""
        if name in self.shape:
            return f"let mut {snake(name)} = [0; {self.shape[name][0]}];"
        first = statements[0][1] if statements[0][0] == "for" else statements[0]
        let = f"let {'mut ' if flow(statements, name)[2] > 1 else ''}{snake(name)}"
        if first[0] in ("set", "read") and first[1] == ("var", name, []):
            return f"{let} ="
        if flow(statements[0], name)[1]:
            return f"{let};"
        return f"let mut {snake(name)} = 0;"

    def assign(self, place, value, op=""):
        target = self.place(place)
        if place[1] in self.manifest["guarded"]:
            at = self.index(place[2][0])
            target = f"*{target[: target.rindex('[')]}.get_mut({at}).ok_or(PAST)?"
        elif op:
            return f"{target} {op}= {bare(value)};"
        return f"{target} = {bare(value)};"

    def statement(self, node, locals_=(), last=False):
        kind = node[0]
        if kind == "break":
            return "break;"
        if kind == "do":
            return self.call(("call", *node[1:])) + ";" + self.check(node[1])
        if kind == "return":
            value = f"Ok({'()' if node[1] is None else bare(self.number(node[1]))})"
            return value if last else f"return {value};"
        if kind == "if":
            _, test, then, rest = node
            code = f"if {bare(self.truth(test))} {{\n{self.body(then, locals_, last)}\n}}"
            if not rest:
                return code
            if len(rest) == 1 and rest[0][0] == "if":
                return f"{code} else {self.statement(rest[0], locals_, last)}"
            return f"{code} else {{\n{self.body(rest, locals_, last)}\n}}"
        if kind == "while":
            head = "loop" if node[1] == ("num", 1) else f"while {bare(self.truth(node[1]))}"
            return f"{head} {{\n{self.body(node[2], locals_)}\n}}"
        if kind == "for":
            return self.loop(node, locals_)
        if kind == "read":
            place, (_, name, arguments) = node[1:]
            sized = ", ".join(
                str(a[1]) if a[0] == "num" else f"{self.number(a)} as u32" for a in arguments
            )
            to = self.type(place)
            if self.is_flag(node[2]):
                value = "self.bits.flag()?"
                value = value if to == "bool" else f"i32::from({value})"
            else:
                cast = "" if to == "u32" or name == "su" else " as i32"
                value = f"self.bits.{name}({sized})?{cast}"
            return self.assign(place, value) + self.check(place[1], place[2])
        place, value = node[1:]
        if value[0] == "var" and self.place(place) == self.place(value):
            return ""
        if self.type(place) != "bool":
            if value[0] == "bin" and value[2] == place and not self.is_bool(value):
                return self.assign(place, self.number(value[3]), value[1])
            return self.assign(place, self.number(value))
        if value[0] == "num":
            return self.assign(place, "true" if value[1] else "false")
        return self.assign(place, self.truth(value))

    def is_range(self, node):
        """Whether a loop counts up to what it does not change, as `for in` does."""
        _, (_, place, _), test, step, body = node
        changed = {n[1][1] for n in walk(body) if n[0] in ("set", "read")}
        return (
            test[0] == "bin"
            and test[1] in ("<", "<=")
            and test[2] == place
            and step == ("set", place, ("bin", "+", place, ("num", 1)))
            and not changed & {place[1], *(n[1] for n in walk(test[3]) if n[0] == "var")}
            and ("break",) not in walk(body)
            and place[1] not in self.owner
        )

    def is_counter(self, name, body):
        loops = [n for n in walk(body) if n[0] == "for" and n[1][1][1] == name]
        return bool(loops) and all(self.is_range(n) for n in loops)

    def loop(self, node, locals_=()):
        _, first, test, step, body = node
        place = first[1]
        if self.is_range(node):
            to = ("=" if test[1] == "<=" else "") + self.number(test[3])
            start = self.number(first[2])
            return f"for {snake(place[1])} in {start}..{to} {{\n{self.body(body, locals_)}\n}}"
        turn = f"{self.body(body, locals_)}\n{self.statement(step)}"
        return f"{self.statement(first)}\nwhile {bare(self.truth(test))} {{\n{turn}\n}}"

    def function(self, name):
        section, parameters, body = self.parsed[name]
        changed = [n[1][1] for n in walk(body) if n[0] in ("set", "read")]
        mine = [
            variable
            for variable in dict.fromkeys(changed)
            if not (self.is_slot(variable) or variable in self.owner or variable in parameters)
            and not self.is_counter(variable, body)
        ]
        code = self.body(body, mine, self.returns[name])
        takes = "".join(f", {'mut ' if p in changed else ''}{snake(p)}: i32" for p in parameters)
        gives, end = ("i32", "") if self.returns[name] else ("()", "\nOk(())")
        head = f"/// {section}\npub(super) fn {snake(name)}(&mut self{takes}) -> Result<{gives}, Error>"
        return f"{head} {{\n{code}{end}\n}}\n"

    def struct(self, name):
        fields, of = {}, {}
        for variable, owner in self.owner.items():
            if owner == name:
                other = of.setdefault(self.field(variable), variable)
                if self.shape.get(other) != self.shape.get(variable):
                    raise SystemExit(f"{other} and {variable} are one field: rename one")
                kind = self.kind.get(variable, "i32")
                for extent in reversed(self.shape.get(variable, [])):
                    kind = f"[{kind}; {extent}]"
                fields[self.field(variable)] = kind
        listed = "".join(f"pub {field}: {kind},\n" for field, kind in fields.items())
        zeros = "".join(
            f"{field}: {re.sub('i32|u32', '0', kind).replace('bool', 'false')},\n"
            for field, kind in fields.items()
        )
        for field, kind in self.manifest["nested"].get(name, {}).items():
            listed += f"pub {field}: {kind},\n"
            zeros += f"{field}: {kind}::ZERO,\n"
        return (
            f"#[derive(Clone, Debug, PartialEq, Eq)]\npub struct {name} {{\n{listed}}}\n\n"
            f"impl {name} {{\npub const ZERO: Self = Self {{\n{zeros}}};\n}}\n\n"
        )

    def compile(self, constants):
        methods = "\n".join(self.function(name) for name in self.functions)
        structs = "".join(self.struct(name) for name in self.manifest["roots"])
        named = "".join(
            f"pub(super) const {name}: i32 = {constants[name]};\n"
            for name in sorted(self.constants | set(self.manifest["constants"]))
        )
        return f"{named}\n{structs}impl Syntax<'_, '_> {{\n{methods}}}\n"
