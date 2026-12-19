mod csv;
mod sql;
use sql::{Function::*, Plan, Test};
use std::{
    collections::BTreeMap,
    env,
    fs::File,
    io::{self, BufRead, BufReader, BufWriter, Write},
    process::ExitCode,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn cmp<T: Ord>(a: T, op: &str, b: T) -> bool {
    match op {
        "=" => a == b,
        "<>" | "!=" => a != b,
        "<" => a < b,
        ">" => a > b,
        "<=" => a <= b,
        ">=" => a >= b,
        _ => unreachable!(),
    }
}
fn number(s: &str, r: usize, c: usize) -> Result<i64> {
    s.parse().map_err(|_| {
        format!(
            "record {r}, field {} expected signed integer, got {s:?}",
            c + 1
        )
        .into()
    })
}
fn matches(plan: &Plan, row: &[String], record: usize) -> Result<bool> {
    for (c, test) in &plan.predicates {
        let s = &row[*c];
        let pass = match test {
            Test::Null(want) => s.is_empty() == *want,
            _ if s.is_empty() => false,
            Test::Text(op, v) => cmp(s, op, v),
            Test::Number(op, n) => cmp(number(s, record, *c)?, op, *n),
        };
        if !pass {
            return Ok(false);
        }
    }
    Ok(true)
}
#[derive(Default, Clone)]
struct Acc {
    n: u64,
    value: i128,
}

fn execute(
    mut input: csv::Csv<impl BufRead>,
    out: &mut impl Write,
    p: Plan,
    width: usize,
) -> Result<()> {
    let grouped = p.grouped();
    let init = || vec![Acc::default(); p.items.len()];
    let mut map = BTreeMap::new();
    if grouped && p.groups.is_empty() {
        map.insert(Vec::<String>::new(), init());
    }
    csv::emit(out, p.items.iter().map(|i| &i.label))?;
    while let Some(row) = input.next()? {
        let r = input.record;
        if row.len() != width {
            return Err(format!("record {r} expected {width} fields, found {}", row.len()).into());
        }
        if !matches(&p, &row, r)? {
            continue;
        }
        if !grouped {
            csv::emit(out, p.items.iter().map(|i| &row[i.col.unwrap()]))?;
            continue;
        }
        let key = p.groups.iter().map(|&i| row[i].clone()).collect();
        let state = map.entry(key).or_insert_with(init);
        for (a, i) in state.iter_mut().zip(&p.items) {
            if i.f == Key || i.col.is_some_and(|c| row[c].is_empty()) {
                continue;
            }
            if i.f != Count {
                let c = i.col.unwrap();
                let n = number(&row[c], r, c)? as i128;
                a.value = match i.f {
                    Sum | Avg => a.value + n,
                    Min if a.n > 0 => a.value.min(n),
                    Max if a.n > 0 => a.value.max(n),
                    _ => n,
                };
            }
            a.n += 1;
        }
    }
    for (key, state) in map {
        csv::emit(
            out,
            state.iter().zip(&p.items).map(|(a, i)| match i.f {
                Key => key[p.groups.iter().position(|&c| Some(c) == i.col).unwrap()].clone(),
                Count => a.n.to_string(),
                _ if a.n == 0 => String::new(),
                Avg => (a.value as f64 / a.n as f64).to_string(),
                _ => a.value.to_string(),
            }),
        )?;
    }
    Ok(())
}

const HELP: &str = "rivulet [--explain] FILE|- 'SELECT ... FROM data [WHERE ...] [GROUP BY ...]'
Example: rivulet examples/orders.csv 'SELECT city, SUM(cents) AS total FROM data GROUP BY city'
Use - for stdin. Empty fields are NULL. Numeric operations require signed integers.
Functions: COUNT(*), COUNT(column), SUM, AVG, MIN, MAX. See README.md for the grammar.";
fn run() -> Result<()> {
    let mut args = env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        writeln!(io::stdout(), "{HELP}")?;
        return Ok(());
    }
    if args.len() == 1 && args[0] == "--version" {
        writeln!(io::stdout(), "rivulet {}", env!("CARGO_PKG_VERSION"))?;
        return Ok(());
    }
    let explain = args.first().is_some_and(|a| a == "--explain");
    if explain {
        args.remove(0);
    }
    if args.len() != 2 {
        return Err(HELP.into());
    }
    let reader: Box<dyn BufRead> = if args[0] == "-" {
        Box::new(io::stdin().lock())
    } else {
        Box::new(BufReader::new(
            File::open(&args[0]).map_err(|e| format!("{:?} {e}", args[0]))?,
        ))
    };
    let mut input = csv::Csv {
        input: reader,
        record: 0,
    };
    let header = input.next()?.ok_or("missing CSV header")?;
    let plan = sql::parse(args[1].to_str().ok_or("SQL must be UTF-8")?, &header)?;
    let mut out = BufWriter::new(io::stdout().lock());
    if explain {
        out.write_all(plan.explain(&header).as_bytes())?
    } else {
        execute(input, &mut out, plan, header.len())?
    }
    out.flush()?;
    Ok(())
}
fn main() -> ExitCode {
    if let Err(e) = run() {
        eprintln!("rivulet: {e}");
        ExitCode::from(2)
    } else {
        ExitCode::SUCCESS
    }
}
