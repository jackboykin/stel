//! The kernel module judged as the optimizer left it.
//!
//! `host.o` is the Rust half. Its undefined symbols are everything that half
//! asks of the kernel, the C glue and Rust's own `core`; the ones that are
//! panics are counted call site by call site. `stel.o` is both halves linked,
//! and gives the call graph. Over it, with each frame as its compiler laid it
//! out, the deepest path a thread can take plus the deepest the interrupt can
//! take on top of it stays under the budget.

use std::collections::{BTreeMap, BTreeSet};

use super::debt;

/// Stack the module may use below its entry points, in bytes: half of the
/// 16 KiB the kernel gives a thread. The kernel has used some of the rest
/// before the module is called, and what the module calls uses more.
const STACK_BUDGET: u64 = 8192;
/// The function the glue registers as the interrupt handler.
const INTERRUPT: &str = "stel_irq";
/// What a call pushes before the callee's frame begins.
const RETURN_ADDRESS: u64 = 8;

pub(crate) fn check(dir: &str) -> Result<Vec<String>, String> {
    let (host, module) = (format!("{dir}/host.o"), format!("{dir}/stel.o"));
    let mut problems = Vec::new();
    asks(&host, &mut problems)?;

    let mut frames = BTreeMap::new();
    for line in tool("llvm-readelf", &["--stack-sizes", &module])?.lines() {
        let mut words = line.split_whitespace();
        if let (Some(size), Some(function), None) = (words.next(), words.next(), words.next())
            && let Ok(size) = size.parse::<u64>()
        {
            frames.insert(function.to_owned(), size);
        }
    }
    let su = format!("{dir}/glue.su");
    for line in super::read(&su)?.lines() {
        let unreadable = || format!("{su}: a line the lint cannot read: {line}");
        let [place, size, kind] = line.split('\t').collect::<Vec<_>>()[..] else {
            return Err(unreadable());
        };
        let function = place.rsplit(':').next().ok_or_else(unreadable)?;
        if kind != "static" && kind != "dynamic,bounded" {
            problems.push(format!(
                "{function}: its frame has no fixed size ({kind}); give the array a constant length"
            ));
        }
        frames.insert(function.to_owned(), size.parse().map_err(|_| unreadable())?);
    }

    let listing = tool(
        "llvm-objdump",
        &[
            "--disassemble",
            "--reloc",
            "--no-show-raw-insn",
            "--no-leading-addr",
            &module,
        ],
    )?;
    let graph = Graph::read(&listing, &frames, &mut problems)?;
    let names = demangled(&module)?;
    let show = |path: &[&str]| {
        let line = |f: &&str| {
            format!(
                "{:5}  {}",
                graph.frames.get(*f).copied().unwrap_or(0),
                names.get(*f).map_or(*f, String::as_str)
            )
        };
        path.iter().map(line).collect::<Vec<_>>().join("\n    ")
    };
    let mut deepest = BTreeMap::new();
    for function in graph.calls.keys() {
        if let Err(cycle) = graph.deepest(function, &mut Vec::new(), &mut deepest) {
            problems.push(format!(
                "recursion, so no bound on the stack; make it a loop:\n    {}",
                show(&cycle)
            ));
            return Ok(problems);
        }
    }
    let depth = |function: &str| deepest.get(function).map_or(0, |(depth, _)| *depth);
    let thread = deepest
        .iter()
        .max_by_key(|(_, (depth, _))| *depth)
        .map_or(INTERRUPT, |(function, _)| function);
    if !graph.calls.contains_key(INTERRUPT) {
        problems.push(format!("`{INTERRUPT}` is not in the module; name the interrupt handler in tools/lint/src/object.rs"));
    }
    let (thread_depth, interrupt_depth) = (
        depth(thread) + RETURN_ADDRESS,
        depth(INTERRUPT) + RETURN_ADDRESS,
    );
    println!(
        "stack: {thread_depth} B on the deepest path, {interrupt_depth} B more under the interrupt, of {STACK_BUDGET} B"
    );
    if thread_depth + interrupt_depth > STACK_BUDGET {
        problems.push(format!(
            "the stack can reach {thread_depth} + {interrupt_depth} B, over the budget of {STACK_BUDGET} B. \
             Move a large local into the device or the caller's storage. The deepest path:\n    {}\n  and under the interrupt:\n    {}",
            show(&path(thread, &deepest)),
            show(&path(INTERRUPT, &deepest)),
        ));
    }
    Ok(problems)
}

/// The deepest way down from a function, callee by callee.
fn path<'a>(from: &'a str, deepest: &BTreeMap<&'a str, (u64, Option<&'a str>)>) -> Vec<&'a str> {
    let mut path = vec![from];
    while let Some((_, Some(next))) = deepest.get(path[path.len() - 1]) {
        path.push(next);
    }
    path
}

fn asks(host: &str, problems: &mut Vec<String>) -> Result<(), String> {
    let mut asks = BTreeMap::new();
    for line in tool("llvm-nm", &["--undefined-only", "--demangle", host])?.lines() {
        let name = line
            .trim_start()
            .strip_prefix("U ")
            .ok_or_else(|| format!("llvm-nm printed what the lint cannot read: {line}"))?;
        asks.insert(name.to_owned(), 1);
    }
    // A site is a place in the source. A panic is handed where it was called
    // from, a constant its call loads last, so the copies inlining makes of
    // one site name one constant and count once.
    let mut sites: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let (mut code, mut constant) = (false, "");
    for line in tool("llvm-objdump", &["--reloc", "--demangle", host])?.lines() {
        if let Some(section) = line.strip_prefix("RELOCATION RECORDS FOR [") {
            code = section.starts_with(".text")
                || section.starts_with(".init.text")
                || section.starts_with(".exit.text");
            constant = "";
        } else if let (true, Some((at, target))) = (code, line.split_once(" R_X86_64_PLT32 ")) {
            let name = target
                .trim_start()
                .rsplit_once(['-', '+'])
                .map_or(target, |(name, _addend)| name);
            if debt::PANIC_SITES.iter().any(|(panic, _)| *panic == name) {
                // A call that loads no constant is a site of its own.
                let from = if constant.is_empty() { at } else { constant };
                sites
                    .entry(name.to_owned())
                    .or_default()
                    .insert(from.to_owned());
            }
            constant = "";
        } else if let (true, Some((_, target))) = (code, line.split_once(" R_X86_64_32S ")) {
            constant = target.trim_start();
        }
    }
    let panics: BTreeMap<&str, usize> = debt::PANIC_SITES.iter().copied().collect();
    let asks: BTreeMap<&str, usize> = asks
        .keys()
        .filter(|a| !panics.contains_key(a.as_str()))
        .map(|a| (a.as_str(), 1))
        .collect();
    debt::ASK.judge(&debt::once(debt::ASKS), &asks, problems);
    debt::PANIC.judge(
        &panics,
        &(sites.iter())
            .map(|(name, from)| (name.as_str(), from.len()))
            .collect(),
        problems,
    );
    Ok(())
}

/// A call returns to its caller's frame; a jump to another function leaves
/// the caller's frame behind first.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Edge {
    Call,
    Jump,
}

/// Every function the module defines, with its frame and where it goes.
/// Functions the module only calls, the kernel's, are not in it.
#[derive(Default, Debug)]
struct Graph {
    frames: BTreeMap<String, u64>,
    calls: BTreeMap<String, Vec<(Edge, String)>>,
}

impl Graph {
    fn read(
        listing: &str,
        frames: &BTreeMap<String, u64>,
        problems: &mut Vec<String>,
    ) -> Result<Graph, String> {
        let mut graph = Graph::default();
        let mut function = "";
        let mut lines = listing.lines().peekable();
        while let Some(line) = lines.next() {
            if let Some(label) = line.strip_prefix('<').and_then(|l| l.strip_suffix(">:")) {
                // The padding before a function is not one.
                if !label.starts_with("__pfx_") {
                    function = label;
                    graph.calls.entry(function.to_owned()).or_default();
                }
                continue;
            }
            let Some(instruction) = line
                .strip_prefix(|c: char| c.is_whitespace())
                .map(str::trim_start)
            else {
                continue;
            };
            for register in ["%xmm", "%ymm", "%zmm", "%st", "%mm"] {
                if instruction.contains(register) {
                    problems.push(format!("{function}: touches {register}, which the kernel does not save for it: `{instruction}`"));
                }
            }
            let (mnemonic, operand) = instruction.split_once('\t').unwrap_or((instruction, ""));
            let edge = if mnemonic.starts_with("call") {
                Edge::Call
            } else if mnemonic.starts_with('j') {
                Edge::Jump
            } else {
                continue;
            };
            if operand.starts_with('*') {
                problems.push(format!("{function}: an indirect {mnemonic}, which no call graph can follow: `{instruction}`"));
                continue;
            }
            // A target the linker has yet to fill in is named by the relocation on the next line.
            let relocated = lines
                .peek()
                .and_then(|next| next.trim_start().strip_prefix("R_X86_64_"))
                .map(|relocation| {
                    let symbol = relocation.split_whitespace().nth(1).unwrap_or("");
                    symbol
                        .rsplit_once(['-', '+'])
                        .map_or(symbol, |(name, _addend)| name)
                });
            let target = match relocated {
                Some(symbol) => symbol,
                None => {
                    let named = operand
                        .split_once('<')
                        .and_then(|(_, rest)| rest.strip_suffix('>'));
                    let symbol = named.ok_or_else(|| {
                        format!("llvm-objdump printed a jump the lint cannot read: {line}")
                    })?;
                    let (symbol, offset) = symbol.split_once('+').unwrap_or((symbol, ""));
                    // A jump inside the function stays in its frame.
                    if symbol == function && (edge == Edge::Jump || !offset.is_empty()) {
                        continue;
                    }
                    symbol
                }
            };
            if target.starts_with("__x86_indirect_thunk") {
                problems.push(format!(
                    "{function}: an indirect {mnemonic}, which no call graph can follow"
                ));
            }
            graph
                .calls
                .entry(function.to_owned())
                .or_default()
                .push((edge, target.to_owned()));
        }
        for function in graph.calls.keys() {
            // The cold half of a function the compiler split runs in the function's frame.
            let whole = function.strip_suffix(".cold").unwrap_or(function);
            match frames.get(whole) {
                Some(frame) => drop(graph.frames.insert(function.clone(), *frame)),
                None => problems.push(format!(
                    "{function}: no compiler gave its frame a size, so the stack has no bound"
                )),
            }
        }
        Ok(graph)
    }

    /// The most stack `function` and everything below it can use, and the
    /// callee that takes it there, into `known`. `Err` is a cycle.
    fn deepest<'a>(
        &'a self,
        function: &'a str,
        above: &mut Vec<&'a str>,
        known: &mut BTreeMap<&'a str, (u64, Option<&'a str>)>,
    ) -> Result<u64, Vec<&'a str>> {
        if let Some((depth, _)) = known.get(function) {
            return Ok(*depth);
        }
        let Some(calls) = self.calls.get(function) else {
            return Ok(0);
        };
        if let Some(at) = above.iter().position(|f| *f == function) {
            return Err(above[at..].iter().copied().chain([function]).collect());
        }
        above.push(function);
        let frame = self.frames.get(function).copied().unwrap_or(0);
        let mut most = (frame, None);
        for (edge, callee) in calls {
            let below = self.deepest(callee, above, known)?;
            let depth = match edge {
                Edge::Call => frame + RETURN_ADDRESS + below,
                Edge::Jump => frame.max(below),
            };
            if depth > most.0 {
                most = (
                    depth,
                    self.calls.contains_key(callee).then_some(callee.as_str()),
                );
            }
        }
        above.pop();
        known.insert(function, most);
        Ok(most.0)
    }
}

/// Each symbol the module defines, by the name the compiler gave it, as a person would write it.
fn demangled(module: &str) -> Result<BTreeMap<String, String>, String> {
    let raw = tool("llvm-nm", &["--defined-only", "--no-sort", module])?;
    let readable = tool(
        "llvm-nm",
        &["--defined-only", "--no-sort", "--demangle", module],
    )?;
    let name = |line: &str| line.splitn(3, ' ').nth(2).unwrap_or("").to_owned();
    Ok(raw
        .lines()
        .map(name)
        .zip(readable.lines().map(name))
        .collect())
}

fn tool(name: &str, args: &[&str]) -> Result<String, String> {
    let out = super::run(name, args)?;
    if !out.status.success() {
        return Err(format!("{name}: {}", String::from_utf8_lossy(&out.stderr)));
    }
    String::from_utf8(out.stdout).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::{BTreeMap, Edge, Graph};

    fn graph(listing: &str, frames: &[(&str, u64)]) -> (Graph, Vec<String>) {
        let frames = frames
            .iter()
            .map(|(f, size)| ((*f).to_owned(), *size))
            .collect();
        let mut problems = Vec::new();
        let graph = Graph::read(listing, &frames, &mut problems).unwrap();
        (graph, problems)
    }

    const LISTING: &str = "
<__pfx_a>:
\tnop
<a>:
\tpushq\t%rbp
\tcallq\t0x19 <a+0x9>
\t\tR_X86_64_PLT32\t__fentry__-0x4
\tcallq\t0x40 <b>
\tje\t0x30 <a+0x20>
\tjmp\t0x80 <c>
<b>:
\tcallq\t0x99 <b+0x9>
\t\tR_X86_64_PLT32\tc-0x4
\tjmp\t0x25 <b+0x15>
\t\tR_X86_64_PLT32\t__x86_return_thunk-0x4
<c>:
\tretq
<c.cold>:
\tud2
";

    #[test]
    fn the_deepest_path_adds_calls_and_not_jumps() {
        let (graph, problems) = graph(LISTING, &[("a", 100), ("b", 16), ("c", 200)]);
        assert_eq!(problems, [""; 0]);
        assert_eq!(
            graph.calls["a"],
            [
                (Edge::Call, "__fentry__".into()),
                (Edge::Call, "b".into()),
                (Edge::Jump, "c".into())
            ]
        );
        assert_eq!(graph.frames["c.cold"], 200);
        let mut known = BTreeMap::new();
        // a calls b, which calls c: 100 + 8 + 16 + 8 + 200. Jumping to c from a would be only 200.
        assert_eq!(graph.deepest("a", &mut Vec::new(), &mut known), Ok(332));
        assert_eq!(known["a"], (332, Some("b")));
        assert_eq!(known["b"], (224, Some("c")));
    }

    #[test]
    fn what_has_no_bound_is_refused() {
        let (_, problems) = graph(LISTING, &[("a", 100), ("b", 16)]);
        assert_eq!(
            problems.len(),
            2,
            "c and c.cold have no frame: {problems:?}"
        );

        let (_, problems) = graph(
            "<a>:\n\tcallq\t*%rax\n\tmovaps\t%xmm0, (%rdi)\n",
            &[("a", 8)],
        );
        assert_eq!(
            problems.len(),
            2,
            "an indirect call and a vector register: {problems:?}"
        );

        let (mutual, _) = graph(
            "<a>:\n\tcallq\t0x10 <b>\n<b>:\n\tcallq\t0x0 <a>\n",
            &[("a", 8), ("b", 8)],
        );
        assert_eq!(
            mutual.deepest("a", &mut Vec::new(), &mut BTreeMap::new()),
            Err(vec!["a", "b", "a"])
        );
        let (direct, _) = graph("<a>:\n\tcallq\t0x0 <a>\n", &[("a", 8)]);
        assert_eq!(
            direct.deepest("a", &mut Vec::new(), &mut BTreeMap::new()),
            Err(vec!["a", "a"])
        );
    }
}
