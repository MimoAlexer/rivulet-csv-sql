"""Generate deterministic narrow and high-cardinality inputs and time the CLI."""
import csv
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

exe = Path(__file__).resolve().parents[1] / 'target/release/rivulet'
rows = int(sys.argv[1]) if len(sys.argv)>1 else 100000
if rows < 1:
    sys.exit('Expected a positive row count')
with tempfile.TemporaryDirectory() as folder:
    path = Path(folder)/'orders.csv'
    with path.open('w', newline='') as f:
        writer = csv.writer(f)
        writer.writerow(['id','city','cents','note'])
        for i in range(rows):
            writer.writerow([i, f'City, {i%64}', None if i%13==0 else i%1000, 'a\n"b"' if i%17==0 else 'ok'])
    print(rows, 'rows,', path.stat().st_size, 'bytes')
    for query in ['select id, note from data where cents >= 900',
                  'select city, count(*), sum(cents) from data group by city',
                  'select id, max(cents) from data group by id']:
        times = []
        for _ in range(4):
            start = time.perf_counter()
            subprocess.run([exe,path,query],stdout=subprocess.DEVNULL,check=True)
            times.append(time.perf_counter()-start)
        print(f'{statistics.median(times[1:]):.4f}s  {query}')
