"""Build a deterministic JSON array fixture in the ignored Cargo target folder."""
from pathlib import Path
import argparse

parser = argparse.ArgumentParser()
parser.add_argument("records", type=int)
n = parser.parse_args().records
if n < 10000:
    parser.error("Use at least 10000 records to exercise indexed loading.")
path = Path(__file__).parent / "target" / f"{n}.json"
path.parent.mkdir(exist_ok=True)
with path.open("xb") as out:
    out.write(b"[\n")
    for i in range(n):
        if i:
            out.write(b",\n")
        active = "false" if i % 2 else "true"
        record = (
            f'{{"id":{i},"name":"Device {i:07d}","region":"sector-{i % 90:02d}",'
            f'"active":{active},"message":"Telemetry record {i:07d} processed successfully"}}'
        )
        out.write(record.encode())
    out.write(b"\n]\n")
print(path, path.stat().st_size, "bytes")
