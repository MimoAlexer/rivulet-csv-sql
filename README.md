# Rivulet

Run one read-only SQL query against a UTF-8 CSV file or pipe. The native executable uses only the Rust standard library. All queries address a single table named `data`.

## First run

Use Rust and Cargo (tested with 1.85.1), plus a native linker. From the extracted rivulet directory on Linux or macOS, run

```sh
cargo build --release --offline --locked
R=./target/release/rivulet
"$R" --help
"$R" examples/orders.csv 'SELECT city, COUNT(*) AS orders, SUM(cents) AS total FROM data GROUP BY city'
```

Expected CSV

```csv
city,orders,total
"London, UK",2,425
Oslo,3,400
```

Oslo has three orders, including one pending amount. COUNT(*) includes that order. SUM skips it. The refund contributes -50.

```sh
"$R" - "SELECT city, note FROM data WHERE cents IS NULL AND city = 'Oslo'" < examples/orders.csv
"$R" --explain examples/orders.csv 'SELECT city, SUM(cents) AS total FROM data WHERE cents > 0 GROUP BY city'
```

The first command returns a header and `Oslo,Pending`. The second reads only the header and prints the bound operators in execution order. It checks column references and grouping rules. It cannot validate data rows or estimate their cost.

## Query language

```text
SELECT ( * | item [, item ...] ) FROM data
  [WHERE test [AND test ...]]
  [GROUP BY column [, column ...]] [;]

item   = ( column | COUNT(*) | function(column) ) [AS name]
function = COUNT | SUM | AVG | MIN | MAX
test   = column IS [NOT] NULL | column operator literal
operator = = | <> | != | < | <= | > | >=
literal = signed decimal integer | 'text'
```

* Names and keywords ignore ASCII case. Bare names begin with an ASCII letter or underscore and continue with those characters or digits. Double-quote other names. Double a quote inside either kind of SQL quote, as in `'O''Brien'` or `"size ""M"""`. Use AS for distinct output names when selecting expressions with identical labels.
* CSV values stay text during projection and grouping. Text literals compare by UTF-8 bytes. For example, `'10'` sorts before `'2'`. Integer literals trigger numeric comparison. Numeric inputs must parse as signed 64-bit base-ten integers without padding spaces. Use integer cents for currency. SUM uses a signed 128-bit accumulator. AVG converts that sum and the count to double precision for division. MIN and MAX are numeric.
* An empty field, even quoted, is NULL. The text NULL is ordinary text. Comparisons against missing fields never pass. AND evaluates left to right and stops at the first failed condition. Only evaluated numeric operations check their inputs.
* COUNT(*) counts rows. Other functions skip NULL. Without matching values COUNT returns zero and other functions return NULL. A global aggregate always emits one row. Grouping emits one row per distinct key tuple, combining NULLs. Each projected plain column must be a grouping key in an aggregate query.
* Projections preserve file order. Groups appear in ascending text key order with NULL first. An ordered map keeps one accumulator vector per group. Memory grows with the largest record and the number and size of distinct keys. There is no disk spill. High-cardinality groups can exhaust memory.
* No joins, OR, arithmetic expressions, nested queries, floating-point inputs, ORDER BY or LIMIT.

## Input and failure behavior

The first record must contain unique nonempty headers. A leading UTF-8 BOM is accepted. Use commas and LF or CRLF endings. Double quotes can enclose commas and line breaks. Double an embedded double quote. Blank records represent one NULL field. Width must match the header. Whitespace is preserved. Output uses LF and writes NULL as an empty quoted field.

Success exits with 0. Usage, input, query and I/O errors produce diagnostics on stderr and exit 2. Record numbering starts at 1 for the header, including when a record spans lines. A streamed result can be partial on error. Check the exit status before consuming it and avoid redirecting output onto the input file. Output preserves user data verbatim, including values a spreadsheet may interpret as formulas.

## Verification and benchmarks

Use Python 3.10+ with sqlite3 for the independent checks and benchmark on a Unix-like system. No pip packages are required. Run from the project root.

```sh
cargo test --offline --locked
cargo build --release --offline --locked
python3 tests/oracle.py
python3 bench/run.py 100000
```

The Rust tests invoke the executable over stdin. The Python oracle constructs typed SQLite rows independently of the CSV reader, writes quoted CSV with Python, then compares headers and ordered results for 30 queries over four seeded datasets. It explicitly orders SQLite groups. Invalid inputs, diagnostics and wide integer sums are tested separately in Rust.

The benchmark generates a temporary fixture with missing numbers, quoted commas and multiline notes. It runs each query once to warm caches, then reports the median of three wall-clock times including process startup, file reading and CSV formatting with stdout discarded. One Linux run on 100,000 rows (2,481,233 bytes) took 20.7 ms for filtered projection, 34.1 ms for 64 groups and 134.6 ms for 100,000 groups. These numbers are illustrative and depend on hardware and load.

## Source map

* src/csv.rs reads logical records and escapes output.
* src/sql.rs tokenizes SQL and binds names to column positions for execution and explanation.
* src/main.rs handles arguments, filtering, streaming projection and aggregation.
