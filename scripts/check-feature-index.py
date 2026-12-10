"""Verify that the published migration index covers the audited upstream inventory."""
from collections import Counter
from pathlib import Path
import re
root=Path(__file__).resolve().parents[1]
expected=Counter((root/"docs-site/fastapi-topics.txt").read_text().splitlines())
spec=(root/"docs/feature-index.md").read_text()
linked=Counter(re.findall(r"https://github\.com/fastapi/fastapi/blob/db70c3c1a3369c2a0ae26ceb92239abaf305e17b/(docs/en/docs/[^)]+\.md)",spec))
if expected != linked:
    raise SystemExit(f"Missing or duplicated topic: {expected-linked}; unexpected: {linked-expected}")
print(f"All {len(expected)} upstream chapters accounted for.")
