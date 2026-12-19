use std::{
    io::Write,
    process::{Command, Output, Stdio},
};
fn run(input: &str, q: &str, explain: bool) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rivulet"));
    if explain {
        cmd.arg("--explain");
    }
    let mut child = cmd
        .args(["-", q])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}
#[test]
fn invalid_queries() {
    for q in [
        "select x from data",
        "select sum(*) from data",
        "select a,count(*) from data",
        "select * from data; drop table data",
        "select a from data where a = '",
        "select * from data where a=1 or a=2",
        "select * from other",
    ] {
        let o = run("a\n1\n", q, false);
        assert_eq!(o.status.code(), Some(2), "{q}");
        assert!(o.stdout.is_empty());
    }
}
#[test]
fn invalid_input() {
    for s in [
        "",
        "a,A\n",
        "a,\n",
        "a\n\"oops",
        "a\n\"x\"y",
        "a\nb\"c",
        "a,b\n1",
        "a\n1,2",
    ] {
        assert_eq!(
            run(s, "select * from data", false).status.code(),
            Some(2),
            "{s}"
        );
    }
    let o = run("a\n1.5", "select sum(a) from data", false);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("record 2, field 1"));
}
#[test]
fn explain_stops_at_header() {
    let o = run(
        "a,b\n\"bad",
        "select a,sum(b) from data where b>1 group by a",
        true,
    );
    assert!(o.status.success());
    let s = String::from_utf8(o.stdout).unwrap();
    for phrase in ["Scan CSV", "Filter", "Aggregate", "Project", "Write CSV"] {
        assert!(s.contains(phrase))
    }
}
#[test]
fn wide_sum() {
    let o = run(
        "x\n9223372036854775807\n2",
        "select sum(x) as n from data",
        false,
    );
    assert!(o.status.success());
    assert_eq!(o.stdout, b"n\n9223372036854775809\n");
}
#[test]
fn bom_and_escape() {
    let o = run(
        "\u{feff}\"a\"\"b\"\r\n\"x\r\ny\"",
        "select \"a\"\"b\" as z from data;",
        false,
    );
    assert!(o.status.success());
    assert_eq!(o.stdout, b"z\n\"x\r\ny\"\n");
}
#[test]
fn lexical_keys_and_typed_filters() {
    let input = "id,n\n02,10\n2,2\n,8\n2,\n";
    for (query, expected) in [
        ("select id from data where n >= '2'", "id\n2\n\"\"\n"),
        ("select id from data where n >= 2", "id\n02\n2\n\"\"\n"),
        (
            "select id,count(n) as qty from data group by id",
            "id,qty\n\"\",1\n02,1\n2,1\n",
        ),
        (
            "select avg(n) as mean from data where id is null",
            "mean\n8\n",
        ),
    ] {
        let o = run(input, query, false);
        assert!(o.status.success());
        assert_eq!(o.stdout, expected.as_bytes());
    }
}
