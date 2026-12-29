---
description: Reproduce the 600-route startup measurement and the single-worker HTTP benchmark. See the FastAPI and FastRust versions and hardware used.
---

# Measuring FastRust API

How long does it take to build the router? How many requests can it serve?
These experiments measure those separately. Both ran on an Apple M1 Pro
with 8 cores, 16 GiB of memory, macOS 27.3 and Rust 1.95.0.

## Building a router

The [Rust benchmark](../crates/fastrust/benches/routers.rs) registers 30
shops with 20 presses apiece. Each of the 600 endpoints has a path parameter,
a query parameter and a typed response. With documentation enabled, startup
also generates the OpenAPI document and serializes it once.

```sh
cargo bench --locked -p fastrust-api --bench routers
```

The baseline is [the previous main revision](https://github.com/pclemente/fastrust-api/commit/f1c4436a13102682406d3d7085c147c1de4ada1a)
with the same benchmark file and `[[bench]]` entry added. Each run warms
up once, then times 21 builds in the optimized bench profile. The timer
stops before the router is dropped. I ran the two binaries six times each,
alternating which went first. All numbers below are in milliseconds.

| Build | OpenAPI | Six run medians | Median |
| --- | --- | --- | ---: |
| 0.3.0 | On | 18.969, 19.557, 19.627, 18.252, 21.795, 16.811 | 19.263 |
| 0.4.0 | On | 6.714, 6.928, 6.833, 6.215, 9.292, 6.865 | 6.849 |
| 0.3.0 | Off | 0.922, 0.794, 0.801, 0.876, 0.896, 0.823 | 0.850 |
| 0.4.0 | Off | 0.876, 0.936, 0.917, 0.815, 0.976, 1.017 | 0.927 |

The largest change is in [building the OpenAPI document](../crates/fastrust/src/app/document.rs).
The renderer can move completed schemas and responses into place and reuse
validation metadata. With document generation disabled, both medians are
under a millisecond and the newer build was slightly slower. Neither timing
includes process startup, network I/O or a Lambda cold start.

## Serving HTTP requests

The starter and its [FastAPI equivalent](../benchmarks/reference.py) handle
the same two requests. `GET /runs/42` parses a path parameter and returns
the number 42. `POST /quotes` parses `{"copies":2}`, validates 1–100 copies
and returns `{"total_cents":900,"currency":"EUR"}`. The Python model uses a
strict integer so both implementations reject `"2"` during the preflight check.

Each row gives the median of five trials. The range shows the lowest and
highest throughput observed, including the slowest Rust GET trial.

| Endpoint | Server | Requests/s | Range, requests/s | p50 (ms) | p95 (ms) |
| --- | --- | ---: | ---: | ---: | ---: |
| `GET /runs/42` | FastRust API 0.4.0 | 28,895 | 13,256–31,157 | 0.464 | 1.141 |
| `GET /runs/42` | FastAPI 0.170.1 | 7,709 | 6,995–8,451 | 1.751 | 3.933 |
| `POST /quotes` | FastRust API 0.4.0 | 22,227 | 21,681–30,774 | 0.531 | 1.504 |
| `POST /quotes` | FastAPI 0.170.1 | 6,680 | 5,095–7,660 | 1.886 | 4.998 |

The release starter executable on this Mac was 3,582,720 bytes (3.42 MiB)
including the offline documentation viewers. The [raw measurements](../benchmarks/sample-0.4.0-m1-pro.json)
include every trial, environment versions and binary size. The earlier
[0.1.0 sample](../benchmarks/sample-m1-pro.json) used different software
versions and three trials on a shared development machine. The spread within
a single run makes direct comparisons between releases unreliable.

### Reproduce the HTTP comparison

On Linux or macOS with Rust 1.95, Python 3.12 and Go 1.22 or later, run
these commands from the repository root.

```sh
python3.12 -m venv /tmp/fastrust-perf
/tmp/fastrust-perf/bin/pip install -r benchmarks/requirements.txt
/tmp/fastrust-perf/bin/python benchmarks/run.py --trials 5 --output /tmp/fastrust-results.json
```

The [runner](../benchmarks/run.py) builds the release starter with its
default features and locked dependencies. It starts that binary and Uvicorn
on separate loopback ports with access logging off, one Tokio worker thread
and one Uvicorn worker. The Python side uses Python 3.12.12, Pydantic 2.14.4,
Uvicorn 0.56.0, uvloop and httptools. The Rust starter keeps its tracing
middleware with the logging filter off.

After checking valid and invalid requests, the [Go client](../benchmarks/client.go)
uses 16 concurrent HTTP/1.1 keep-alive connections. Each trial warms up for
two seconds and measures four seconds. The server order alternates. The
client checks every response and stops on an unexpected status, media type,
body, timeout or connection error.

This is a closed-loop test. Each connection sends its next request only after
the last one finishes. Both servers and the client share the machine, so the
load generator can affect the result. For capacity planning, use a separate
load generator, realistic arrival rates, and your own database, authentication
and deployment limits.
