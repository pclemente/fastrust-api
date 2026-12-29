"""Benchmark the production starter and its FastAPI equivalent on loopback."""
from contextlib import ExitStack, contextmanager
from importlib.metadata import version
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib import error, request
import argparse
import json
import os
import platform
import shutil
import socket
import statistics
import subprocess
import sys
import time
import tomllib

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
BINARY = ROOT / "target/release/starter"
PACKAGES = ("fastapi", "pydantic", "pydantic-core", "starlette", "uvicorn", "uvloop", "httptools")


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def unused_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def get_json(uri, body=None):
    data = json.dumps(body).encode() if body is not None else None
    req = request.Request(uri, data=data, headers={"Content-Type": "application/json"})
    with request.urlopen(req, timeout=2) as resp:
        return json.load(resp)


@contextmanager
def serve(name):
    port = unused_port()
    addr = f"127.0.0.1:{port}"
    base = "http://" + addr
    env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
    if name == "rust":
        cmd = [str(BINARY)]
        env.update(TOKIO_WORKER_THREADS="1", RUST_LOG="off", LISTEN_ADDR=addr)
    else:
        cmd = [sys.executable, "-m", "uvicorn", "reference:app", "--app-dir", str(HERE),
               "--host", "127.0.0.1", "--port", str(port), "--workers", "1",
               "--loop", "uvloop", "--http", "httptools", "--no-access-log"]
    with subprocess.Popen(cmd, cwd=ROOT, env=env) as proc:
        try:
            for _ in range(120):
                if proc.poll() is not None:
                    raise RuntimeError(f"{name} failed to start, exit {proc.returncode}")
                try:
                    if get_json(base + "/runs/42") == 42:
                        break
                except OSError:
                    pass
                time.sleep(0.1)
            else:
                raise RuntimeError(f"{name} did not become ready")
            if get_json(base + "/quotes", {"copies": 2}) != {"total_cents": 900, "currency": "EUR"}:
                raise RuntimeError("quote contract changed")
            for url, payload in [("/runs/not-an-integer", None), ("/quotes", {"copies": 0}),
                                 ("/quotes", {"copies": 101}), ("/quotes", {"copies": "2"})]:
                try:
                    get_json(base + url, payload)
                except error.HTTPError as exc:
                    if exc.code == 422 and json.load(exc).get("detail"):
                        continue
                raise RuntimeError(f"{name} did not reject {url}, {payload} with 422")
            yield base, proc.pid
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--trials", type=int, default=3)
    ap.add_argument("--warm", type=int, default=2, help="warm-up seconds per timed trial")
    ap.add_argument("--duration", type=int, default=4, help="measurement seconds per timed trial")
    ap.add_argument("--connections", type=int, default=16)
    ap.add_argument("--output", type=Path, help="destination for raw results JSON")
    args = ap.parse_args()
    if min(args.trials, args.warm, args.duration, args.connections) <= 0:
        ap.error("all measurement parameters must be positive")
    subprocess.run(["cargo", "build", "--locked", "--release", "-p", "fastrust-starter",
                    "--bin", "starter"], cwd=ROOT, check=True)
    workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]
    info = {
        "fastrust_api": workspace["package"]["version"],
        "system": platform.platform(), "architecture": platform.machine(),
        "rust": output("rustc", "--version"), "go": output("go", "version"),
        "python": platform.python_version(), "packages": {p: version(p) for p in PACKAGES},
        "starter_bytes": BINARY.stat().st_size, "connections": args.connections,
        "trials": args.trials, "duration_s": args.duration, "warmup_s": args.warm,
        "server_workers": 1, "client_gomaxprocs": 2,
    }
    if sys.platform == "darwin":
        info["cpu"] = output("sysctl", "-n", "machdep.cpu.brand_string")
        info["memory_bytes"] = int(output("sysctl", "-n", "hw.memsize"))
        info["logical_cpus"] = int(output("sysctl", "-n", "hw.logicalcpu"))
    samples = []
    with TemporaryDirectory() as build, ExitStack() as stack:
        client = Path(build) / "client"
        subprocess.run(["go", "build", "-o", client, HERE / "client.go"], cwd=ROOT, check=True)
        servers = {name: stack.enter_context(serve(name)) for name in ("rust", "python")}
        for i in range(args.trials):
            for j, endpoint in enumerate(("/runs/42", "/quotes")):
                order = ("rust", "python") if (i + j) % 2 == 0 else ("python", "rust")
                for name in order:
                    base, _ = servers[name]
                    values = subprocess.check_output(
                        [client, "-base", base, "-endpoint", endpoint, "-workers", str(args.connections),
                         "-warm", f"{args.warm}s", "-duration", f"{args.duration}s"],
                        env=dict(os.environ, GOMAXPROCS="2"), text=True)
                    sample = dict(json.loads(values), server=name, endpoint=endpoint, trial=i+1)
                    samples.append(sample)
                    print(f"{name:6} {endpoint:8} {i+1}/{args.trials}: {sample['req_s']:,.0f} req/s", flush=True)
        if shutil.which("ps"):
            info["post_run_rss_kib"] = {
                name: int(output("ps", "-o", "rss=", "-p", str(pid))) for name, (_, pid) in servers.items()
            }
    for endpoint in ("/runs/42", "/quotes"):
        for name in ("rust", "python"):
            rows = [s for s in samples if (s["server"], s["endpoint"]) == (name, endpoint)]
            med = [statistics.median(s[k] for s in rows) for k in ("req_s", "p50_ms", "p95_ms")]
            print(f"{name:6} {endpoint:8}: {med[0]:,.0f} req/s, p50 {med[1]:.3f} ms, p95 {med[2]:.3f} ms")
    if args.output:
        args.output.write_text(json.dumps({"environment": info, "samples": samples}, indent=2) + "\n")


if __name__ == "__main__":
    main()
