"""Compare actual CLI CSV with independently executed SQLite queries."""
import csv
import io
import random
import sqlite3
import subprocess
from pathlib import Path

exe = Path(__file__).resolve().parents[1] / "target/release/rivulet"
rng = random.Random(707)
places = [None, 'A', "O'Brien", 'Z, West', '雪', 'x\r\ny', '"yes"', '  ']
queries = [
    'select * from data',
    'select "full name" as who, n from data where n is null',
    "select town from data where town='O''Brien' and n is not null",
    'select count(*) as rows, count(n) as filled, sum(n) as total, avg(n) as mean from data',
    'select min(n) as low, max(n) as high from data where n>999',
    'select town, count(n) as filled, min(n) as low, max(n) as high, avg(n) as mean from data group by town',
    'select town, "full name", count(*) as qty, sum(n) as total from data group by town, "full name"',
    'select town from data group by town',
    "select town from data where town <> 'A' and town < '雪'",
]
for op in ['=', '!=', '<>', '<', '>', '<=', '>=']:
    for n in [-10, 0, 4]:
        queries.append(f'select town, n from data where n {op} {n}')

checks = 0
for size in [0, 1, 19, 1000]:
    rows = [(rng.choice(places), rng.choice(places), rng.choice([None, None, rng.randint(-20,20)]))
            for _ in range(size)]
    rows += [] if size == 0 else [('A', None, None), ('only null', 'x', None)]
    buf = io.StringIO(newline='')
    writer = csv.writer(buf, quoting=csv.QUOTE_ALL)
    writer.writerow(['town', 'full name', 'n'])
    writer.writerows(rows)
    db = sqlite3.connect(':memory:')
    db.execute('create table data(town text, "full name" text, n integer)')
    db.executemany('insert into data values (?,?,?)', rows)
    for q in queries:
        # Pin SQLite's otherwise unspecified group order to the CLI contract.
        order = ' order by '+q.split(' group by ')[1] if ' group by ' in q else ''
        cur = db.execute(q+order)
        raw = subprocess.check_output([exe, '-', q], input=buf.getvalue().encode())
        result = csv.reader(io.StringIO(raw.decode(), newline=''), strict=True)
        assert next(result) == [c[0] for c in cur.description], q
        for actual, expected in zip(result, cur, strict=True):
            for a, e in zip(actual, expected, strict=True):
                if isinstance(e, float):
                    assert float(a) == e, (q, a, e)
                else:
                    assert a == ('' if e is None else str(e)), (q, a, e)
        checks += 1
    db.close()
print(f'{checks} SQLite comparisons passed')
