"""Run the two services and compare them with the expected wire and OpenAPI contracts."""
from contextlib import contextmanager
from http.client import HTTPConnection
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

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent


def call(port, method, path, headers=None, data=None):
    connection = HTTPConnection("127.0.0.1", port, timeout=4)
    try:
        connection.request(method, path, body=data, headers=headers or {})
        response = connection.getresponse()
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
    if want.json is not ABSENT:
        assert response_headers["content-type"].split(";")[0] == "application/json"
        got = json.loads(raw)
        # Python compares True and 1 as equal; JSON wire types must match too.
        assert json.dumps(got, sort_keys=True) == json.dumps(want.json, sort_keys=True), got
    if want.loc is not None or want.status == 422:
        detail = json.loads(raw)["detail"]
        assert isinstance(detail, list) and detail, detail
        for issue in detail:
            assert isinstance(issue["loc"], list) and issue["msg"] and issue["type"], issue
        if want.loc is not None:
            assert list(want.loc) in [issue["loc"] for issue in detail], detail
    if want.empty:
        assert raw == b"", raw
    for name, value in want.headers.items():
        assert response_headers[name.lower()] == value, response_headers
    if want.redirect_to:
        current = f"http://127.0.0.1:{port}" + case.path
        assert urljoin(current, response_headers["location"]) == urljoin(current, want.redirect_to)


def main():
    if not __debug__:
        raise SystemExit("Run without Python's -O switch: these checks use assert.")
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=ROOT))
    subprocess.run(["cargo", "build", "--locked", "-p", "fastrust-conformance"], cwd=ROOT, check=True)
    binary = Path(metadata["target_directory"]) / "debug" / ("fastrust-conformance.exe" if os.name == "nt" else "fastrust-conformance")
    failures = []
    with tempfile.TemporaryDirectory() as work:
        for name, cmd in [("rust", [binary]), ("python", [sys.executable, HERE/"reference.py"])]:
            with serve(cmd, Path(work)/name) as (port, spec):
                for case in CASES:
                    want = case.python if name == "python" and case.python is not None else case.expected
                    try:
                        probe(port, case, want)
                    except (AssertionError, KeyError, TypeError, ValueError) as err:
                        failures.append(f"{name}: {case.name}: {err}")
                try:
                    contract.check(spec)
                except (AssertionError, KeyError, TypeError, ValueError) as err:
                    # A line number identifies the contract assertion even on bare asserts.
                    import traceback
                    failures.append(f"{name} OpenAPI: {''.join(traceback.format_exception(err))}")
    if failures:
        raise SystemExit("\n".join(failures))
    differences = sum(case.python is not None for case in CASES)
    print(f"PASS: {len(CASES)} HTTP cases per server ({differences} explicit policy differences), "
          "both OpenAPI contracts verified.")


if __name__ == "__main__":
    main()
