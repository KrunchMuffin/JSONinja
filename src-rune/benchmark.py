"""Build a deterministic JSON array or object fixture in the ignored Cargo target folder."""
from pathlib import Path
import argparse

parser = argparse.ArgumentParser()
parser.add_argument("records", type=int)
shape = parser.add_mutually_exclusive_group()
shape.add_argument("--object", action="store_true", help="key each record in one top-level object")
shape.add_argument("--wrapped", action="store_true", help="put the array inside a top-level object")
args = parser.parse_args()
n = args.records
if n < 10000:
    parser.error("Use at least 10000 records to exercise indexed loading.")
path = Path(__file__).parent / "target" / f"{n}{'-object' if args.object else '-wrapped' if args.wrapped else ''}.json"
path.parent.mkdir(exist_ok=True)
with path.open("xb") as out:
    out.write(b"{\n" if args.object else b'{"items":[\n' if args.wrapped else b"[\n")
    for i in range(n):
        if i:
            out.write(b",\n")
        active = "false" if i % 2 else "true"
        record = (
            f'{{"id":{i},"name":"Device {i:07d}","region":"sector-{i % 90:02d}",'
            f'"active":{active},"message":"Telemetry record {i:07d} processed successfully"}}'
        )
        if args.object:
            record = f'"device-{i:07d}":{record}'
        out.write(record.encode())
    out.write(b"\n}\n" if args.object else b"\n]}\n" if args.wrapped else b"\n]\n")
print(path, path.stat().st_size, "bytes")
