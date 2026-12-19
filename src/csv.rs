use crate::Result;
use std::io::{BufRead, Write};

pub struct Csv<R> {
    pub input: R,
    pub record: usize,
}

impl<R: BufRead> Csv<R> {
    pub fn next(&mut self) -> Result<Option<Vec<String>>> {
        let mut line = String::new();
        let mut row = Vec::new();
        let mut field = String::new();
        enum State {
            Start,
            Text,
            Quoted,
            Closed,
        }
        use State::*;
        let mut state = Start;
        loop {
            line.clear();
            if self.input.read_line(&mut line)? == 0 {
                if matches!(state, Quoted) {
                    return Err(format!(
                        "record {} has an unfinished quoted field",
                        self.record + 1
                    )
                    .into());
                }
                return Ok(None);
            }
            if self.record == 0
                && row.is_empty()
                && matches!(state, Start)
                && line.starts_with('\u{feff}')
            {
                line.remove(0);
            }
            let body = line
                .strip_suffix('\n')
                .map(|s| s.strip_suffix('\r').unwrap_or(s))
                .unwrap_or(&line);
            for ch in body.chars() {
                state = match (state, ch) {
                    (Quoted, '"') => Closed,
                    (Quoted, c) => {
                        field.push(c);
                        Quoted
                    }
                    (Closed, '"') => {
                        field.push('"');
                        Quoted
                    }
                    (_, ',') => {
                        row.push(std::mem::take(&mut field));
                        Start
                    }
                    (Start, '"') => Quoted,
                    (Closed, _) | (_, '"') | (_, '\r') => {
                        return Err(format!(
                            "invalid CSV in record {}, field {}",
                            self.record + 1,
                            row.len() + 1
                        )
                        .into())
                    }
                    (_, c) => {
                        field.push(c);
                        Text
                    }
                }
            }
            if matches!(state, Quoted) {
                field.push_str(&line[body.len()..]);
                continue;
            }
            row.push(field);
            self.record += 1;
            return Ok(Some(row));
        }
    }
}

pub fn emit(out: &mut impl Write, fields: impl IntoIterator<Item = impl AsRef<str>>) -> Result<()> {
    for (i, v) in fields.into_iter().enumerate() {
        if i != 0 {
            out.write_all(b",")?
        }
        let s = v.as_ref();
        if s.contains([',', '\n', '\r', '"']) || s.is_empty() {
            write!(out, "\"{}\"", s.replace('"', "\"\""))?
        } else {
            out.write_all(s.as_bytes())?
        }
    }
    out.write_all(b"\n")?;
    Ok(())
}
