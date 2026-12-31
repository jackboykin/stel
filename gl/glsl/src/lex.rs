use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::EXTENSIONS;
use super::budget::Budget;
use super::tree::Bin;

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Tok {
    Name(Arc<str>),
    Int(u32),
    Uint(u32),
    Float(f32),
    Op(&'static str),
    End,
}

#[derive(Clone, PartialEq, Debug)]
enum Word {
    Name(Arc<str>),
    Number(Arc<str>),
    Op(&'static str),
    Other(char),
}

#[derive(Clone, Debug)]
struct At {
    word: Word,
    line: u32,
    /// A macro's own name in its expansion, which expands no further.
    shut: bool,
}

const OPS: &[&str] = &[
    "<<=", ">>=", "##", "++", "--", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "^^", "+=",
    "-=", "*=", "/=", "%=", "&=", "|=", "^=", "(", ")", "[", "]", "{", "}", ".", ",", ";", ":",
    "?", "+", "-", "*", "/", "%", "<", ">", "=", "!", "~", "&", "|", "^", "#",
];

impl At {
    fn name(&self) -> Option<&Arc<str>> {
        match &self.word {
            Word::Name(n) => Some(n),
            _ => None,
        }
    }
}

struct Macro {
    params: Option<HashMap<Arc<str>, usize>>,
    body: Vec<At>,
}

pub(crate) struct Text {
    pub tokens: Vec<(Tok, u32)>,
    pub es3: bool,
    pub budget: Budget,
}

type Failed = (u32, String);

/// Joins lines at a backslash, and adds as many empty ones so that the rest
/// keep their numbers.
fn joined(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut owed = 0;
    for line in source.lines() {
        match line.strip_suffix('\\') {
            Some(more) => {
                out.push_str(more);
                owed += 1;
            }
            None => {
                out.push_str(line);
                out.extend(core::iter::repeat_n('\n', owed + 1));
                owed = 0;
            }
        }
    }
    out
}

fn uncommented(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source.chars().peekable();
    while let Some(c) = rest.next() {
        match (c, rest.peek()) {
            ('/', Some('/')) => while rest.next_if(|&c| c != '\n').is_some() {},
            ('/', Some('*')) => {
                rest.next();
                out.push(' ');
                let mut last = ' ';
                for c in rest.by_ref() {
                    if c == '\n' {
                        out.push('\n');
                    }
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            ('\r', Some('\n')) => {}
            ('\r', _) => out.push('\n'),
            _ => out.push(c),
        }
    }
    out
}

fn words(text: &str, line: u32) -> Vec<At> {
    let mut out = Vec::new();
    let mut rest = text;
    let mut put = |word| {
        out.push(At {
            word,
            line,
            shut: false,
        })
    };
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_whitespace() || c == '\u{b}' || c == '\u{c}' {
            rest = &rest[1..];
            continue;
        }
        let in_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let digit = |c: char| c.is_ascii_digit();
        if digit(c) || c == '.' && rest[1..].starts_with(digit) {
            let hex = rest.starts_with("0x") || rest.starts_with("0X");
            let mut last = ' ';
            let end = rest.find(|c: char| {
                let sign = !hex && matches!(c, '+' | '-') && matches!(last, 'e' | 'E');
                let more = in_name(c) || c == '.' || sign;
                last = c;
                !more
            });
            let (number, after) = rest.split_at(end.unwrap_or(rest.len()));
            put(Word::Number(number.into()));
            rest = after;
        } else if in_name(c) {
            let end = rest.find(|c| !in_name(c)).unwrap_or(rest.len());
            let (name, after) = rest.split_at(end);
            put(Word::Name(name.into()));
            rest = after;
        } else if let Some(op) = OPS.iter().find(|op| rest.starts_with(**op)) {
            put(Word::Op(op));
            rest = &rest[op.len()..];
        } else {
            put(Word::Other(c));
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

struct Lexer {
    macros: HashMap<Arc<str>, Arc<Macro>>,
    /// The macros whose expansions are being read, which expand no further.
    open: HashSet<Arc<str>>,
    line: u32,
    budget: Budget,
}

/// What is left to read: a line's tokens, and above them the expansions met in
/// them, each with its macro's name.
struct Left(Vec<(std::vec::IntoIter<At>, Option<Arc<str>>)>);

fn is(at: Option<&At>, op: &str) -> bool {
    matches!(at, Some(At { word: Word::Op(o), .. }) if *o == op)
}

fn one_name(line: &[At]) -> Option<&Arc<str>> {
    match line {
        [one] => one.name(),
        _ => None,
    }
}

impl Lexer {
    fn fail<T>(&self, why: impl Into<String>) -> Result<T, Failed> {
        Err((self.line, why.into()))
    }

    fn spend(&mut self, n: usize) -> Result<(), Failed> {
        self.budget.spend(n).or_else(|why| self.fail(why))
    }

    fn nest<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T, Failed>) -> Result<T, Failed> {
        self.budget.enter().or_else(|why| self.fail(why))?;
        let done = f(self)?;
        self.budget.leave();
        Ok(done)
    }

    fn next(&mut self, left: &mut Left) -> Option<At> {
        self.peek(left)?;
        left.0.last_mut()?.0.next()
    }

    fn peek<'a>(&mut self, left: &'a mut Left) -> Option<&'a At> {
        while let Some((_, name)) = left.0.pop_if(|(tokens, _)| tokens.len() == 0) {
            if let Some(name) = name {
                self.open.remove(&name);
            }
        }
        left.0.last()?.0.as_slice().first()
    }

    fn expand(&mut self, line: Vec<At>) -> Result<Vec<At>, Failed> {
        let mut out = Vec::new();
        let mut left = Left(vec![(line.into_iter(), None)]);
        while let Some(mut at) = self.next(&mut left) {
            self.spend(1)?;
            let Some(name) = at.name().cloned() else {
                out.push(at);
                continue;
            };
            if &*name == "__LINE__" {
                at.word = Word::Number(at.line.to_string().into());
            }
            at.shut |= self.open.contains(&name);
            let Some(m) = self.macros.get(&name).filter(|_| !at.shut).cloned() else {
                out.push(at);
                continue;
            };
            let mut args = Vec::new();
            if let Some(params) = &m.params {
                if !is(self.peek(&mut left), "(") {
                    out.push(at);
                    continue;
                }
                args = self.args(&name, &mut left)?;
                if params.is_empty() && matches!(&args[..], [one] if one.is_empty()) {
                    args.clear();
                }
                if args.len() != params.len() {
                    return self.fail(format!("macro {name} takes {} arguments", params.len()));
                }
                for a in &mut args {
                    *a = self.nest(|lx| lx.expand(std::mem::take(a)))?;
                }
            }
            let mut body = Vec::new();
            for w in &m.body {
                let param = m.params.as_ref().and_then(|ps| ps.get(w.name()?));
                match param {
                    Some(&p) => {
                        self.spend(args[p].len())?;
                        body.extend_from_slice(&args[p]);
                    }
                    None => body.push(At {
                        line: at.line,
                        ..w.clone()
                    }),
                }
            }
            self.open.insert(Arc::clone(&name));
            left.0.push((body.into_iter(), Some(name)));
        }
        Ok(out)
    }

    fn args(&mut self, name: &str, left: &mut Left) -> Result<Vec<Vec<At>>, Failed> {
        let mut args = vec![Vec::new()];
        let mut deep = 0;
        while let Some(mut a) = self.next(left) {
            self.spend(1)?;
            a.shut |= a.name().is_some_and(|n| self.open.contains(n));
            match a.word {
                Word::Op("(") => deep += 1,
                Word::Op(")") => deep -= 1,
                Word::Op(",") if deep == 1 => {
                    args.push(Vec::new());
                    continue;
                }
                _ => {}
            }
            match args.last_mut() {
                _ if deep == 0 => return Ok(args),
                Some(last) if deep > 1 || !is(Some(&a), "(") => last.push(a),
                _ => {}
            }
        }
        self.fail(format!("the arguments of macro {name} do not end"))
    }

    fn holds(&mut self, line: &[At]) -> Result<bool, Failed> {
        let mut asked = Vec::new();
        let mut i = 0;
        while i < line.len() {
            if line[i].name().is_none_or(|n| &**n != "defined") {
                asked.push(line[i].clone());
                i += 1;
                continue;
            }
            let held = is(line.get(i + 1), "(");
            let Some(name) = line.get(i + 1 + usize::from(held)).and_then(At::name) else {
                return self.fail("`defined` of no name");
            };
            if held && !is(line.get(i + 3), ")") {
                return self.fail("`defined(` with no end");
            }
            let word = Word::Number(u32::from(self.macros.contains_key(name)).to_string().into());
            asked.push(At {
                word,
                ..line[i].clone()
            });
            i += if held { 4 } else { 2 };
        }
        let words = self.expand(asked)?;
        let mut at = 0;
        let v = self.sum(&words, &mut at, 0)?;
        if at != words.len() || words.is_empty() {
            return self.fail("an `#if` that is no integer expression");
        }
        Ok(v != 0)
    }

    fn sum(&mut self, w: &[At], at: &mut usize, least: u8) -> Result<i64, Failed> {
        self.nest(|lx| lx.operand(w, at, least))
    }

    fn operand(&mut self, w: &[At], at: &mut usize, least: u8) -> Result<i64, Failed> {
        let Some(first) = w.get(*at) else {
            return self.fail("an `#if` that ends too soon");
        };
        *at += 1;
        let mut v = match &first.word {
            Word::Number(n) => match number(n) {
                Some(Tok::Int(v) | Tok::Uint(v)) => i64::from(v as i32),
                _ => return self.fail(format!("{n} in an `#if` is no integer")),
            },
            Word::Op("(") => {
                let v = self.sum(w, at, 0)?;
                if !is(w.get(*at), ")") {
                    return self.fail("an `#if` with `(` left open");
                }
                *at += 1;
                v
            }
            Word::Op("-") => self.sum(w, at, 11)?.wrapping_neg(),
            Word::Op("+") => self.sum(w, at, 11)?,
            Word::Op("!") => i64::from(self.sum(w, at, 11)? == 0),
            Word::Op("~") => !self.sum(w, at, 11)?,
            _ => return self.fail("an `#if` names what is no macro"),
        };
        while let Some(At {
            word: Word::Op(op), ..
        }) = w.get(*at)
        {
            let Some((op, level)) = Bin::of(op).filter(|b| b.1 >= least && b.0 != Bin::Differ)
            else {
                break;
            };
            *at += 1;
            let r = self.sum(w, at, level + 1)?;
            let by = |f: fn(i64, i64) -> Option<i64>| f(v, r);
            let done = match op {
                Bin::Either => Some(i64::from(v != 0 || r != 0)),
                Bin::Both => Some(i64::from(v != 0 && r != 0)),
                Bin::Or => Some(v | r),
                Bin::Xor => Some(v ^ r),
                Bin::And => Some(v & r),
                Bin::Eq => Some(i64::from(v == r)),
                Bin::Ne => Some(i64::from(v != r)),
                Bin::Lt => Some(i64::from(v < r)),
                Bin::Gt => Some(i64::from(v > r)),
                Bin::Le => Some(i64::from(v <= r)),
                Bin::Ge => Some(i64::from(v >= r)),
                Bin::Shl => Some(i64::from((v as i32).wrapping_shl(r as u32))),
                Bin::Shr => Some(i64::from((v as i32).wrapping_shr(r as u32))),
                Bin::Add => Some(v.wrapping_add(r)),
                Bin::Sub => Some(v.wrapping_sub(r)),
                Bin::Mul => Some(v.wrapping_mul(r)),
                Bin::Div => by(i64::checked_div),
                Bin::Rem | Bin::Differ => by(i64::checked_rem),
            };
            let Some(done) = done else {
                return self.fail("an `#if` divides by zero");
            };
            v = done;
        }
        Ok(v)
    }

    fn define(&mut self, line: &[At], text: &str) -> Result<(), Failed> {
        let Some(name) = line.first().and_then(At::name) else {
            return self.fail("`#define` of no name");
        };
        if name.starts_with("GL_") || matches!(&**name, "__LINE__" | "__FILE__" | "__VERSION__") {
            return self.fail(format!("{name} cannot be defined"));
        }
        // Parameters follow their name with no space.
        let after = text.split(&**name).nth(1).unwrap_or("");
        let mut body = 1;
        let mut params = None;
        if after.starts_with('(') {
            let end = line.iter().position(|a| a.word == Word::Op(")"));
            let Some(end) = end else {
                return self.fail(format!("the parameters of {name} do not end"));
            };
            let mut names = HashMap::new();
            for (i, a) in line[2..end].iter().enumerate() {
                match &a.word {
                    Word::Name(n) if i % 2 == 0 && !names.contains_key(n) => {
                        names.insert(Arc::clone(n), names.len());
                    }
                    Word::Op(",") if i % 2 == 1 => {}
                    _ => return self.fail(format!("the parameters of {name}")),
                }
            }
            params = Some(names);
            body = end + 1;
        }
        let new = Macro {
            params,
            body: line[body..].to_vec(),
        };
        if let Some(old) = self.macros.get(name) {
            let words = |m: &Macro| m.body.iter().map(|a| a.word.clone()).collect::<Vec<_>>();
            if old.params != new.params || words(old) != words(&new) {
                return self.fail(format!("{name} is defined already, and otherwise"));
            }
        }
        self.macros.insert(Arc::clone(name), new.into());
        Ok(())
    }
}

fn number(text: &str) -> Option<Tok> {
    let (digits, whole) = match text.strip_suffix(['u', 'U']) {
        Some(d) => (d, true),
        None => (text, false),
    };
    let made = |v: u32| if whole { Tok::Uint(v) } else { Tok::Int(v) };
    let hex = digits.strip_prefix("0x").or(digits.strip_prefix("0X"));
    if let Some(hex) = hex {
        return u32::from_str_radix(hex, 16).ok().map(made);
    }
    if digits.bytes().all(|b| b.is_ascii_digit()) {
        let octal = digits.len() > 1 && digits.starts_with('0');
        return u32::from_str_radix(digits, if octal { 8 } else { 10 })
            .ok()
            .map(made);
    }
    let float = text.strip_suffix(['f', 'F']).unwrap_or(text);
    let shape = float
        .bytes()
        .all(|b| matches!(b, b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-'));
    if !shape || whole {
        return None;
    }
    float.parse().ok().map(Tok::Float)
}

struct If {
    on: bool,
    taken: bool,
    last: bool,
}

pub(crate) fn lex(source: &str) -> Result<Text, Failed> {
    let mut text = uncommented(source);
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let first = first.trim().to_owned();
    let version = match words(&first, 1).as_slice() {
        [h, v, n, rest @ ..]
            if h.word == Word::Op("#") && v.word == Word::Name("version".into()) =>
        {
            let es = matches!(rest, [e] if e.word == Word::Name("es".into()));
            match (&n.word, es, rest.is_empty()) {
                (Word::Number(n), true, _) if &**n == "300" => 300,
                (Word::Number(n), _, true) if &**n == "100" => 100,
                _ => return Err((1, "a version that is neither 100 nor 300 es".into())),
            }
        }
        _ => 100,
    };
    let es3 = version == 300;
    if es3 {
        text = uncommented(&joined(source));
    }
    let mut lx = Lexer {
        macros: HashMap::new(),
        line: 0,
        open: HashSet::new(),
        budget: Budget::new(),
    };
    let mut set = |name: &str, value: &str| {
        let body = words(value, 0);
        let params = None;
        lx.macros.insert(name.into(), Macro { params, body }.into());
    };
    set("GL_ES", "1");
    set("GL_FRAGMENT_PRECISION_HIGH", "1");
    set("__VERSION__", &version.to_string());
    set("__FILE__", "0");
    for e in EXTENSIONS {
        set(e, "1");
    }

    let mut out = Vec::new();
    let mut pending: Vec<At> = Vec::new();
    let mut ifs: Vec<If> = Vec::new();
    let mut spoken = false;
    for line in text.split('\n') {
        lx.line = lx.line.wrapping_add(1);
        let these = words(line, lx.line);
        let on = ifs.last().is_none_or(|i| i.on);
        if !is(these.first(), "#") {
            if on {
                spoken |= !these.is_empty();
                pending.extend(these);
            }
            continue;
        }
        out.extend(lx.expand(std::mem::take(&mut pending))?);
        let Some(d) = these.get(1) else { continue };
        let Some(name) = d.name() else {
            if on {
                return lx.fail("a directive with no name");
            }
            continue;
        };
        let rest = &these[2..];
        match &**name {
            "if" | "ifdef" | "ifndef" => {
                let holds = match &**name {
                    _ if !on => false,
                    "if" => lx.holds(rest)?,
                    _ => match one_name(rest) {
                        Some(n) => lx.macros.contains_key(n) == (&**name == "ifdef"),
                        None => return lx.fail(format!("`#{name}` takes one name")),
                    },
                };
                ifs.push(If {
                    on: holds,
                    taken: holds || !on,
                    last: false,
                });
            }
            "elif" | "else" | "endif" => {
                let Some(If { taken, last, .. }) = ifs.pop() else {
                    return lx.fail(format!("`#{name}` with no `#if`"));
                };
                if &**name == "endif" {
                    continue;
                }
                if last {
                    return lx.fail(format!("`#{name}` after `#else`"));
                }
                let on = ifs.last().is_none_or(|i| i.on);
                let holds = on && !taken && (&**name == "else" || lx.holds(rest)?);
                ifs.push(If {
                    on: holds,
                    taken: taken || holds,
                    last: &**name == "else",
                });
            }
            _ if !on => {}
            "define" => {
                let after = line.split_once("define").map_or("", |x| x.1);
                lx.define(rest, after)?;
            }
            "undef" => match one_name(rest) {
                Some(n) if !n.starts_with("GL_") && !n.starts_with("__") => {
                    lx.macros.remove(n);
                }
                _ => return lx.fail("`#undef` takes one name that is not the language's"),
            },
            "error" => {
                let said = line.split_once("error").map_or("", |x| x.1);
                return lx.fail(format!("#error{said}"));
            }
            "version" => {
                if spoken || !out.is_empty() || line.trim() != first {
                    return lx.fail("`#version` must come first");
                }
            }
            "extension" => match rest {
                [e, colon, how] if is(Some(colon), ":") => {
                    let (Some(e), Some(how)) = (e.name(), how.name()) else {
                        return lx.fail("an `#extension` that names nothing");
                    };
                    let known = &**e == "all" || EXTENSIONS.contains(&&**e);
                    match &**how {
                        "require" if !known || &**e == "all" => {
                            return lx.fail(format!("extension {e} is not here"));
                        }
                        "enable" if &**e == "all" => {
                            return lx.fail("`all` can only be warned of or disabled");
                        }
                        "require" | "enable" | "warn" | "disable" => {}
                        _ => return lx.fail(format!("an `#extension` cannot be `{how}`")),
                    }
                }
                _ => return lx.fail("an `#extension` is a name, a colon and what to do"),
            },
            "line" => {
                let said = lx.expand(rest.to_vec())?;
                let mut at = 0;
                let line = lx.sum(&said, &mut at, 0)?;
                if at < said.len() {
                    let file = lx.sum(&said, &mut at, 0)?.to_string();
                    let body = words(&file, 0);
                    let params = None;
                    lx.macros
                        .insert("__FILE__".into(), Macro { params, body }.into());
                }
                if at != said.len() {
                    return lx.fail("`#line` takes a line and a source's number");
                }
                // `#line` numbers the line after it.
                lx.line = (line as u32).wrapping_sub(1);
            }
            "pragma" => {}
            _ => return lx.fail(format!("no directive is called {name}")),
        }
    }
    if !ifs.is_empty() {
        return lx.fail("an `#if` with no `#endif`");
    }
    out.extend(lx.expand(pending)?);
    let mut tokens = Vec::with_capacity(out.len() + 1);
    for At { word, line, .. } in out {
        let tok = match word {
            Word::Name(n) => Tok::Name(n),
            Word::Op(o @ ("#" | "##")) => return Err((line, format!("`{o}` out of place"))),
            Word::Op(o) => Tok::Op(o),
            Word::Number(n) => match number(&n) {
                Some(Tok::Uint(_)) if !es3 => {
                    return Err((
                        line,
                        format!("{n}: unsigned integers came with version 300"),
                    ));
                }
                Some(t) => t,
                None => return Err((line, format!("{n} is no number"))),
            },
            Word::Other(c) => return Err((line, format!("`{c}` is in no token"))),
        };
        tokens.push((tok, line));
    }
    let end = tokens.last().map_or(1, |t| t.1);
    tokens.push((Tok::End, end));
    Ok(Text {
        tokens,
        es3,
        budget: lx.budget,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(source: &str) -> Vec<Tok> {
        let text = lex(source).expect("lexes");
        text.tokens.into_iter().map(|t| t.0).collect()
    }

    fn ints(source: &str) -> Vec<u32> {
        let of = of(source).into_iter();
        of.filter_map(|t| if let Tok::Int(v) = t { Some(v) } else { None })
            .collect()
    }

    #[test]
    fn macros_open_and_a_name_opens_once() {
        assert_eq!(
            ints("#define A 1\n#define F(x, y) y x A\nF((2), 3) A"),
            [3, 2, 1, 1]
        );
        assert_eq!(ints("#define F(x) x\n#define G F\nG(4) F(F(5))"), [4, 5]);
        let gives = format!("#define F(x) x\n#define G F\n{}", "G(4) ".repeat(100));
        assert_eq!(ints(&gives), [4; 100]);
        for own in ["#define S S\nS", "#define S A\n#define A S\nS"] {
            assert_eq!(of(own), [Tok::Name("S".into()), Tok::End]);
        }
        assert_eq!(ints("#define F(x) 1\nF(\n(2,3)\n) 7"), [1, 7]);
    }

    #[test]
    fn a_line_has_the_number_it_is_given() {
        assert_eq!(ints("__LINE__\n\n__LINE__"), [1, 3]);
        assert_eq!(
            ints("#define A 4\n#line A\n__LINE__ __FILE__\n__LINE__"),
            [4, 0, 5]
        );
        assert_eq!(ints("#line 2+5 9\n__LINE__ __FILE__"), [7, 9]);
        assert!(lex("#line").is_err() && lex("#line 1 2 3").is_err());
    }

    #[test]
    fn a_line_goes_on_past_a_backslash_and_so_does_a_comment() {
        let of = |s: &str| ints(&format!("#version 300 es\n{s}"));
        assert_eq!(of("// 1 \\\n2\n3 __LINE__"), [3, 4]);
        assert_eq!(of("#define A 1 + \\\n 2\nA"), [1, 2]);
        assert!(lex("1 \\\n2").is_err());
    }

    #[test]
    fn only_the_branch_that_holds_counts() {
        let of = |c: &str| ints(&format!("#if {c}\n1\n#elif GL_ES\n2\n#else\n3\n#endif"));
        assert_eq!(of("defined(X) || 2 * 3 == 7 - 1"), [1]);
        assert_eq!(of("defined X && 1"), [2]);
        assert_eq!(of("-1 < 0 && !defined(GL_ES)"), [2]);
        assert_eq!(
            ints("#ifdef GL_OES_EGL_image_external\n1\n#endif\n#if 0\n#if 1\n2\n#endif\n#endif"),
            [1]
        );
    }

    #[test]
    fn numbers_are_what_they_are_written_as() {
        assert_eq!(
            of("#version 300 es\n0x1Fu 010 1.5 .5e1 2.f"),
            [
                Tok::Uint(31),
                Tok::Int(8),
                Tok::Float(1.5),
                Tok::Float(5.0),
                Tok::Float(2.0),
                Tok::End,
            ]
        );
        assert!(lex("1u").is_err() && lex("08").is_err());
    }

    #[test]
    fn what_a_directive_cannot_be_is_an_error() {
        for bad in [
            "#if",
            "#endif",
            "#if 1",
            "#if X\n#endif",
            "#define GL_X 1",
            "#foo",
            "#error no",
            "int a;\n#version 100",
            "#define A 1\n#define A 2",
            "#extension all : require",
        ] {
            assert!(lex(bad).is_err(), "{bad}");
        }
    }
}
