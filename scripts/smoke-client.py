#!/usr/bin/env python3
"""Generate the starter's Python SDK in a temporary directory and call a live starter."""
from argparse import ArgumentParser
from http import HTTPStatus
from pathlib import Path
import os
import subprocess
import sys
import sysconfig
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("base_url", nargs="?", default="http://127.0.0.1:8000")
    url = parser.parse_args().base_url
    with TemporaryDirectory(prefix="fastrust-client-") as work:
        subprocess.run(
            [
                sys.executable, "-m", "openapi_python_client", "generate",
                "--path", str(ROOT / "docs/openapi.json"), "--meta", "none",
                "--output-path", str(Path(work) / "print_client"), "--fail-on-warning",
            ],
            cwd=work,
            # The generator calls its bundled ruff executable via PATH.
            env={**os.environ, "PATH": sysconfig.get_path("scripts") + os.pathsep + os.environ["PATH"]},
            check=True,
        )
        sys.path.insert(0, work)
        from print_client import Client
        from print_client.api.operations import health
        from print_client.api.printing import quote, run_number
        from print_client.models import InputQuoteRequest, OutputQuote, QuoteResponse422

        with Client(base_url=url, raise_on_unexpected_status=True) as client:
            valid = quote.sync_detailed(client=client, body=InputQuoteRequest(copies=3))
            assert valid.status_code == HTTPStatus.OK
            assert isinstance(valid.parsed, OutputQuote)
            assert (valid.parsed.total_cents, valid.parsed.currency) == (1350, "EUR")

            rejected = quote.sync_detailed(client=client, body=InputQuoteRequest(copies=0))
            assert rejected.status_code == HTTPStatus.UNPROCESSABLE_ENTITY
            assert isinstance(rejected.parsed, QuoteResponse422)
            assert rejected.parsed.detail[0].loc == ["body", "copies"]

            assert run_number.sync(42, client=client) == 42
            probe = health.sync_detailed(client=client)
            assert probe.status_code == HTTPStatus.NO_CONTENT and probe.content == b""
    print("Generated client verified: typed quote, typed validation error, path argument, empty 204.")


if __name__ == "__main__":
    main()
