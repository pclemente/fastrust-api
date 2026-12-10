#!/usr/bin/env python3
"""Refresh the two offline OpenAPI viewers from integrity-pinned npm releases."""
import base64
import gzip
import hashlib
import io
import pathlib
import sys
import tarfile
import urllib.request

ASSETS = pathlib.Path(__file__).resolve().parents[1] / "crates/fastrust/assets"
PACKAGES = [
    ("swagger-ui-dist", "5.36.0", "Lt6/Kb0gXmLdiabLhvso4VdJP9V7qJWB0zh0gzeXUV3+CMOTzMmvpJRSXN7EAjfwixwmoi9ezDbLHiexC7lA9A==", {
        "oauth2-redirect.html": "oauth2-redirect.html", "oauth2-redirect.js": "oauth2-redirect.js.gz",
        "swagger-ui.css": "swagger-ui.css.gz", "swagger-ui-bundle.js": "swagger-ui-bundle.js.gz",
        "LICENSE": "licenses/swagger-ui-LICENSE", "NOTICE": "licenses/swagger-ui-NOTICE",
        "swagger-ui-bundle.js.LICENSE.txt": "licenses/swagger-ui-dependencies.txt",
    }),
    ("redoc", "2.5.4", "M6jWhG1qoBnH6TFmzJnstyCZ87HmOY/UzDm78mHiYihEdlV/YcS9ogOo1NlElnJMeLsyxHFe2yFc4sNjHTrABQ==", {
        "bundles/redoc.standalone.js": "redoc.standalone.js.gz",
        "LICENSE": "licenses/redoc-LICENSE",
        "bundles/redoc.standalone.js.LICENSE.txt": "licenses/redoc-dependencies.txt",
    }),
]

# The upstream viewer otherwise fetches its attribution icon from a CDN.
# Preserve the actual icon and link; inline only this pinned image.
logo_url = "https://cdn.redoc.ly/redoc/logo-mini.svg"
if len(sys.argv) == 2:
    logo = (pathlib.Path(sys.argv[1]) / "redoc-logo-mini.svg").read_bytes()
else:
    with urllib.request.urlopen(logo_url, timeout=45) as response:
        logo = response.read()
if hashlib.sha256(logo).hexdigest() != "1dab4315f8de2177b2b2726b29e84a26314c69cd27d692228947c0058793d5a7":
    raise SystemExit("Unexpected ReDoc logo checksum")
for name, version, checksum, mapping in PACKAGES:
    archive = f"{name}-{version}.tgz"
    if len(sys.argv) == 2:
        data = (pathlib.Path(sys.argv[1]) / archive).read_bytes()
    else:
        with urllib.request.urlopen(f"https://registry.npmjs.org/{name}/-/{archive}", timeout=45) as response:
            data = response.read()
    if hashlib.sha512(data).digest() != base64.b64decode(checksum):
        raise SystemExit(f"Unexpected SHA-512 for {archive}")
    with tarfile.open(fileobj=io.BytesIO(data)) as package:
        for source, target in mapping.items():
            content = package.extractfile("package/" + source).read()
            if target == "redoc.standalone.js.gz":
                if logo_url.encode() not in content:
                    raise SystemExit("Check whether the viewer still needs the logo patch")
                content = content.replace(logo_url.encode(), b"data:image/svg+xml;base64," + base64.b64encode(logo))
            dest = ASSETS / target
            dest.parent.mkdir(parents=True, exist_ok=True)
            if dest.suffix == ".gz":
                content = gzip.compress(content, compresslevel=9, mtime=0)
            dest.write_bytes(content)
