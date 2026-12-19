use crate::Result;
use std::collections::{HashSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Function {
    Key,
    Count,
    Sum,
    Avg,
    Min,
    Max,
}
pub struct Item {
    pub f: Function,
    pub col: Option<usize>,
    pub label: String,
}
#[derive(Debug)]
pub enum Test {
    Null(bool),
    Number(String, i64),
    Text(String, String),
}
pub struct Plan {
    pub items: Vec<Item>,
    pub predicates: Vec<(usize, Test)>,
    pub groups: Vec<usize>,
}
impl Plan {
    pub fn grouped(&self) -> bool {
        !self.groups.is_empty() || self.items.iter().any(|i| i.f != Function::Key)
    }
    pub fn explain(&self, h: &[String]) -> String {
        let mut s = format!("Scan CSV ({} columns)\n", h.len());
        for (i, t) in &self.predicates {
            s += &format!("  Filter {:?} {t:?}\n", h[*i]);
        }
        if self.grouped() {
            s += &format!(
                "  Aggregate (ordered map) by {:?}\n",
                self.groups.iter().map(|&i| &h[i]).collect::<Vec<_>>()
            );
        }
        for item in &self.items {
            s += &format!(
                "  Project {:?}({:?}) as {:?}\n",
                item.f,
                item.col.map_or("*", |i| h[i].as_str()),
                item.label
            )
        }
        s + "  Write CSV\n"
    }
}

// Keep delimiters on quoted tokens so keywords cannot capture quoted names.
fn lex(sql: &str) -> Result<VecDeque<String>> {
    let mut tokens = VecDeque::new();
    let mut it = sql.chars().peekable();
    while let Some(c) = it.next() {
        if c.is_whitespace() {
            continue;
        }
        let mut s = c.to_string();
        match c {
            '\'' | '"' => loop {
                let ch = it.next().ok_or("unterminated SQL quote")?;
                if ch == c {
                    if it.peek() == Some(&c) {
                        it.next();
                    } else {
                        s.push(c);
                        break;
                    }
                }
                s.push(ch);
            },
            '<' | '>' | '!' => {
                if it.peek() == Some(&'=') || (c == '<' && it.peek() == Some(&'>')) {
                    s.push(it.next().unwrap())
                }
            }
            '=' | ',' | '(' | ')' | '*' | ';' => (),
            _ if c.is_ascii_alphanumeric() || c == '_' || c == '-' => {
                while it
                    .peek()
                    .is_some_and(|x| x.is_ascii_alphanumeric() || *x == '_')
                {
                    s.push(it.next().unwrap())
                }
            }
            _ => return Err(format!("unexpected SQL character {c:?}").into()),
        }
        tokens.push_back(s)
    }
    Ok(tokens)
}
struct Parser<'a> {
    tokens: VecDeque<String>,
    header: &'a [String],
}
impl Parser<'_> {
    fn take(&mut self) -> Result<String> {
        self.tokens
            .pop_front()
            .ok_or_else(|| "unexpected end of SQL".into())
    }
    fn eat(&mut self, s: &str) -> bool {
        if self
            .tokens
            .front()
            .is_some_and(|x| x.eq_ignore_ascii_case(s))
        {
            self.tokens.pop_front();
            true
        } else {
            false
        }
    }
    fn need(&mut self, s: &str) -> Result<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(format!("expected {s}, got {:?}", self.tokens.front()).into())
        }
    }
    fn name(&mut self) -> Result<String> {
        let n = self.take()?;
        if n.starts_with('"') && n.len() > 2 {
            return Ok(n[1..n.len() - 1].to_string());
        }
        if n.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            Ok(n)
        } else {
            Err(format!("expected column or alias, got {n:?}").into())
        }
    }
    fn lookup(&self, n: &str) -> Result<usize> {
        self.header
            .iter()
            .position(|h| h.eq_ignore_ascii_case(n))
            .ok_or_else(|| format!("unknown column {n:?}").into())
    }
    fn column(&mut self) -> Result<usize> {
        let n = self.name()?;
        self.lookup(&n)
    }
    fn item(&mut self) -> Result<Item> {
        use Function::*;
        let name = self.name()?;
        let (f, col, mut label) = if self.eat("(") {
            let op = name.to_ascii_uppercase();
            let f = match op.as_str() {
                "COUNT" => Count,
                "MIN" => Min,
                "MAX" => Max,
                "SUM" => Sum,
                "AVG" => Avg,
                _ => return Err(format!("unknown function {name}").into()),
            };
            let col = if f == Count && self.eat("*") {
                None
            } else {
                Some(self.column()?)
            };
            self.need(")")?;
            (
                f,
                col,
                format!("{}({})", op, col.map_or("*", |i| self.header[i].as_str())),
            )
        } else {
            let i = self.lookup(&name)?;
            (Key, Some(i), self.header[i].clone())
        };
        if self.eat("AS") {
            label = self.name()?
        }
        Ok(Item { f, col, label })
    }
    fn test(&mut self) -> Result<Test> {
        if self.eat("IS") {
            let neg = self.eat("NOT");
            self.need("NULL")?;
            return Ok(Test::Null(!neg));
        }
        let op = self.take()?;
        if !matches!(op.as_str(), "=" | "!=" | "<>" | "<" | ">" | "<=" | ">=") {
            return Err(format!("expected comparison operator, got {op:?}").into());
        }
        let v = self.take()?;
        if v.starts_with('\'') {
            Ok(Test::Text(op, v[1..v.len() - 1].to_string()))
        } else {
            Ok(Test::Number(
                op,
                v.parse()
                    .map_err(|_| format!("expected integer or quoted string, got {v:?}"))?,
            ))
        }
    }
}

pub fn parse(sql: &str, h: &[String]) -> Result<Plan> {
    let mut names = HashSet::new();
    for n in h {
        if n.is_empty() || !names.insert(n.to_ascii_lowercase()) {
            return Err(format!("empty or duplicate header {n:?}").into());
        }
    }
    let mut p = Parser {
        tokens: lex(sql)?,
        header: h,
    };
    p.need("SELECT")?;
    let mut items = vec![];
    if p.eat("*") {
        items.extend(h.iter().enumerate().map(|(i, n)| Item {
            col: Some(i),
            f: Function::Key,
            label: n.clone(),
        }))
    } else {
        loop {
            items.push(p.item()?);
            if !p.eat(",") {
                break;
            }
        }
    }
    p.need("FROM")?;
    p.need("data")?;
    let mut predicates = vec![];
    if p.eat("WHERE") {
        loop {
            predicates.push((p.column()?, p.test()?));
            if !p.eat("AND") {
                break;
            }
        }
    }
    let mut groups = vec![];
    if p.eat("GROUP") {
        p.need("BY")?;
        loop {
            groups.push(p.column()?);
            if !p.eat(",") {
                break;
            }
        }
    }
    p.eat(";");
    if let Some(t) = p.tokens.front() {
        return Err(format!("unexpected token {t:?}").into());
    }
    let plan = Plan {
        items,
        predicates,
        groups,
    };
    if plan.grouped() {
        for item in &plan.items {
            if item.f == Function::Key && !plan.groups.contains(&item.col.unwrap()) {
                return Err(format!("{:?} must appear in GROUP BY", item.label).into());
            }
        }
    }
    Ok(plan)
}
