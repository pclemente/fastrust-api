"""Match the migration index to the same FastAPI release as the wire tests."""
from collections import Counter
from pathlib import Path
import re

root = Path(__file__).resolve().parents[1]
requirements = (root / "conformance/requirements.txt").read_text().splitlines()
version, = (line.removeprefix("fastapi==") for line in requirements if line.startswith("fastapi=="))
expected = Counter((root / "docs-site/fastapi-topics.txt").read_text().splitlines())
spec = (root / "docs/feature-index.md").read_text()
prefix = f"https://github.com/fastapi/fastapi/blob/{version}/"
linked = Counter(re.findall(re.escape(prefix) + r"(docs/en/docs/[^)]+\.md)", spec))
if expected != linked:
    raise SystemExit(f"Missing or duplicated topic: {expected-linked}; unexpected: {linked-expected}")
print(f"Checked {len(expected)} upstream chapters against FastAPI {version}.")
