//! One scan of the tree by ast-grep, as the nodes each rule matched.

use super::json::{self, Value};

pub(crate) struct Find {
    pub rule: String,
    pub file: String,
    /// One-based, as an editor counts.
    pub line: u64,
    pub column: u64,
    pub start: u64,
    pub end: u64,
    pub text: String,
    /// The rule's message when it is a rule that fails the lint by matching.
    pub error: Option<String>,
}

impl Find {
    pub(crate) fn holds(&self, other: &Find) -> bool {
        self.file == other.file && self.start <= other.start && other.end <= self.end
    }
}

pub(crate) fn scan() -> Result<Vec<Find>, String> {
    let out = super::run("ast-grep", &["scan", "--json=stream"])?;
    let text = String::from_utf8(out.stdout).map_err(|e| format!("ast-grep scan: {e}"))?;
    let finds: Vec<Find> = text
        .lines()
        .map(|line| {
            find(line)
                .ok_or_else(|| format!("ast-grep scan printed what the lint cannot read: {line}"))
        })
        .collect::<Result<_, _>>()?;
    // ast-grep also exits nonzero when a rule of severity `error` matched.
    if !out.status.success() && finds.iter().all(|f| f.error.is_none()) {
        return Err(format!(
            "ast-grep scan: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(finds)
}

fn find(line: &str) -> Option<Find> {
    let v = json::parse(line)?;
    let range = v.get("range")?;
    let offset = range.get("byteOffset")?;
    let start = range.get("start")?;
    let field = |v: &Value, key: &str| Some(v.get(key)?.str()?.to_owned());
    Some(Find {
        rule: field(&v, "ruleId")?,
        file: field(&v, "file")?,
        line: start.get("line")?.number()? + 1,
        column: start.get("column")?.number()? + 1,
        start: offset.get("start")?.number()?,
        end: offset.get("end")?.number()?,
        text: field(&v, "text")?,
        error: (v.get("severity")?.str()? == "error")
            .then(|| field(&v, "message"))
            .flatten(),
    })
}
