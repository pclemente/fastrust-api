"""Run the two services and compare them with the expected wire and OpenAPI contracts."""
import argparse
import asyncio
from contextlib import contextmanager
from http.client import HTTPConnection
from importlib.metadata import version
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
from urllib.parse import urljoin

from cases import ABSENT, CASES
import contract
from mcp import Client

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent


def call(port, method, path, headers=None, data=None):
    connection = HTTPConnection("127.0.0.1", port, timeout=4)
    try:
        connection.request(method, path, body=data, headers=headers or {})
        response = connection.getresponse()
        lengths = response.headers.get_all("Content-Length", [])
        assert len(lengths) <= 1, f"duplicate Content-Length: {lengths}"
        return response.status, {k.lower(): v for k, v in response.getheaders()}, response.read()
    finally:
        connection.close()


@contextmanager
def serve(command, port_file):
    env = dict(os.environ, PORT_FILE=str(port_file), PYTHONDONTWRITEBYTECODE="1")
    with subprocess.Popen(command, env=env, cwd=ROOT) as proc:
        try:
            for _ in range(200):
                if proc.poll() is not None:
                    raise RuntimeError(f"{command[0]} exited during startup: {proc.returncode}")
                port = port_file.read_text().strip() if port_file.exists() else ""
                if port:
                    try:
                        status, _, raw = call(int(port), "GET", "/openapi.json")
                    except (ConnectionError, TimeoutError):
                        pass
                    else:
                        if status == 200:
                            yield int(port), json.loads(raw)
                            return
                time.sleep(.05)
            raise RuntimeError(f"{command[0]} did not start")
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()


def probe(port, case, want):
    headers = dict(case.headers)
    data = case.raw.encode() if case.raw is not None else None
    if case.body is not ABSENT:
        headers["Content-Type"] = "application/json"
        data = json.dumps(case.body).encode()
    status, response_headers, raw = call(port, case.method, case.path, headers, data)
    assert status == want.status, f"expected {want.status}, got {status}: {raw!r}"
    if status == 204:
        assert "content-length" not in response_headers, response_headers
    if want.json is not ABSENT:
        assert response_headers["content-type"].split(";")[0] == "application/json"
        got = json.loads(raw)
        # Python compares True and 1 as equal; JSON wire types must match too.
        assert json.dumps(got, sort_keys=True) == json.dumps(want.json, sort_keys=True), got
    if want.loc is not None or (want.status == 422 and case.method != "HEAD"):
        detail = json.loads(raw)["detail"]
        assert isinstance(detail, list) and detail, detail
        for issue in detail:
            assert isinstance(issue["loc"], list) and issue["msg"] and issue["type"], issue
        if want.loc is not None:
            assert list(want.loc) in [issue["loc"] for issue in detail], detail
    if want.stream is not None:
        assert raw == want.stream, raw
    if want.empty:
        assert raw == b"", raw
    for name, value in want.headers.items():
        actual = response_headers[name.lower()]
        if name.lower() == "content-type":
            assert actual.split(";")[0] == value, response_headers
        elif name.lower() == "allow":
            assert sorted(v.strip() for v in actual.split(",")) == sorted(value.split(", ")), response_headers
        else:
            assert actual == value, response_headers
    if want.redirect_to:
        current = f"http://127.0.0.1:{port}" + case.path
        assert urljoin(current, response_headers["location"]) == urljoin(current, want.redirect_to)
    if case.example:
        # Only the synthetic print jobs are published. Never copy arbitrary
        # request headers, cookies or server metadata into the public site.
        assert (case.method, case.path) == ("POST", "/v1/jobs")
        assert set(headers) == {"Content-Type"}
        assert response_headers["content-type"].split(";")[0] == "application/json"
        return ({"content_type": headers["Content-Type"], "body": data.decode()},
                {"status": status, "body": json.loads(raw)})


async def check_tools(port):
    async with Client(f"http://127.0.0.1:{port}/mcp", read_timeout_seconds=5) as client:
        assert (client.server_info.name, client.server_info.version) == ("Conformance", "1")
        tool, = (await client.list_tools()).tools
        assert tool.name == "get_stock" and tool.input_schema["required"] == ["item"]
        result = await client.call_tool(tool.name, {"item": "paper"})
        assert not result.is_error and result.structured_content == {"available": 5}, result
        missing = await client.call_tool(tool.name, {})
        assert missing.is_error, missing


def main():
    if not __debug__:
        raise SystemExit("Run without Python's -O switch: these checks use assert.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--record-jobs", action="store_true",
                        help="refresh the public comparison after both servers pass")
    args = parser.parse_args()
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=ROOT))
    subprocess.run(["cargo", "build", "--locked", "-p", "fastrust-conformance"], cwd=ROOT, check=True)
    binary = Path(metadata["target_directory"]) / "debug" / ("fastrust-conformance.exe" if os.name == "nt" else "fastrust-conformance")
    failures = []
    jobs = {}
    with tempfile.TemporaryDirectory() as work:
        for name, cmd in [("rust", [binary]), ("python", [sys.executable, HERE/"reference.py"])]:
            with serve(cmd, Path(work)/name) as (port, spec):
                for case in CASES:
                    want = case.python if name == "python" and case.python is not None else case.expected
                    try:
                        result = probe(port, case, want)
                        if case.example:
                            request, response = result
                            pair = jobs.setdefault(case.example, {"request": request})
                            assert name not in pair and request == pair["request"], case.example
                            pair[name] = response
                    except (AssertionError, KeyError, TypeError, ValueError) as err:
                        failures.append(f"{name}: {case.name}: {err}")
                try:
                    contract.check(spec, name)
                except (AssertionError, KeyError, TypeError, ValueError) as err:
                    # A line number identifies the contract assertion even on bare asserts.
                    import traceback
                    failures.append(f"{name} OpenAPI: {''.join(traceback.format_exception(err))}")
                asyncio.run(check_tools(port))
    if failures:
        raise SystemExit("\n".join(failures))
    examples = HERE / "print-jobs.json"
    workspace_version = next(pkg["version"] for pkg in metadata["packages"]
                             if pkg["name"] == "fastrust-conformance")
    recorded = {"fastapi": version("fastapi"), "fastrust": workspace_version, "jobs": jobs}
    snapshot = json.dumps(recorded, ensure_ascii=False, indent=2, sort_keys=True) + "\n"
    if args.record_jobs:
        examples.write_text(snapshot)
    elif examples.read_text() != snapshot:
        raise SystemExit("Public responses changed. Run conformance/run.py --record-jobs and review the diff.")
    differences = sum(case.python is not None for case in CASES)
    print(f"PASS: {len(CASES)} HTTP cases per server ({differences} explicit policy differences), "
          "both OpenAPI contracts and MCP tool calls verified.")


if __name__ == "__main__":
    main()
