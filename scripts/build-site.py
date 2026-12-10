"""Build a standalone documentation site from the checked-in starter contract."""
import gzip
from pathlib import Path
import shutil
import sys

root = Path(__file__).resolve().parents[1]
out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
for page in ("index.html", "reference.html"):
    shutil.copyfile(root / "site" / page, out / page)
shutil.copyfile(root / "docs/openapi.json", out / "openapi.json")
shutil.copyfile(root / "docs/media/social-card.png", out / "social-card.png")
assets = root / "crates/fastrust/assets"
(out / "redoc.js").write_bytes(gzip.decompress((assets / "redoc.standalone.js.gz").read_bytes()))
shutil.copytree(assets / "licenses", out / "licenses", dirs_exist_ok=True)
