# Measuring the HTTP path

These two handlers from the starter fit in memory and have no downstream calls. One parses a path parameter and serializes an integer (`GET /runs/42`). The other deserializes JSON, checks that the integer is between 1 and 100, and serializes a quote (`POST /quotes` with `{"copies":2}`). The [Python service](../benchmarks/reference.py) implements the same operations using FastAPI and Pydantic.

## A local sample, December 10, 2026

These measurements are for [v0.1.0](https://github.com/pclemente/fastrust-api/releases/tag/v0.1.0). Rerun the script for another release or workload.

Apple M1 Pro (8 cores, 16 GiB), macOS 27.2.1. Rust 1.95.0; Python 3.12.12; FastAPI 0.167.0, Pydantic 2.14.4 and Uvicorn 0.56.0; Go 1.26.5. Each row shows the median of three trials. The range spans the lowest and highest throughput measured for that row.

| Endpoint | Server | Requests/s | Range, requests/s | p50 (ms) | p95 (ms) |
| --- | --- | ---: | ---: | ---: | ---: |
| `GET /runs/42` | FastRust API | 35,355 | 33,990–36,860 | 0.408 | 0.898 |
| `GET /runs/42` | FastAPI | 10,381 | 10,247–10,476 | 1.346 | 2.677 |
| `POST /quotes` | FastRust API | 31,605 | 28,525–37,343 | 0.436 | 1.071 |
| `POST /quotes` | FastAPI | 9,288 | 8,714–9,554 | 1.499 | 3.023 |

The stripped Rust starter was 3,482,624 bytes (3.32 MiB) with the offline documentation included. That is the executable on this Mac, not a container image or a Lambda deployment package.

This was a shared development machine. The spread between trials reflects background load as well as the servers and client. The results describe these small HTTP handlers and this setup; they do not measure database work, TLS, cold starts, idle memory guarantees, or either framework on Kubernetes. [Raw measurements and environment](../benchmarks/sample-m1-pro.json).

## Reproduce

Use Linux or macOS with Rust 1.95, Python 3.12, and Go 1.22 or later. From the repository root:

```sh
python3.12 -m venv /tmp/fastrust-perf
/tmp/fastrust-perf/bin/pip install -r benchmarks/requirements.txt
/tmp/fastrust-perf/bin/python benchmarks/run.py --output /tmp/fastrust-results.json
```

The runner builds the release starter with the checked-in Cargo lockfile and default features. It starts that binary and Uvicorn on separate loopback ports, switches off access logs, and sets one Tokio worker thread and one Uvicorn worker. Uvicorn uses uvloop and httptools. The Rust starter still runs its normal tracing middleware with the logging filter off.

Before timing, the runner checks a valid request and four validation failures against each server. The [Go client](../benchmarks/client.go) uses HTTP/1.1 keep-alive and 16 concurrent connections. It decodes and checks every measured response. Each sample has two seconds of warmup followed by four seconds of measurement; each server/endpoint pair runs three times, alternating the order of the servers. The driver fails on an unexpected status, media type, response body, timeout or connection error.

These are **closed-loop** measurements: each client connection sends its next request after reading the previous response. The latency percentiles therefore describe completed requests at this concurrency, not time spent queueing under a fixed arrival rate. The client shares the host with both servers; Python and Rust can be limited by different parts of the setup. Use a separate load generator and your own traffic profile when sizing a service.
