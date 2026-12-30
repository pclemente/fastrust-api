"""Build the landing page, searchable manual, rustdoc and sample API reference.

Install docs-site/requirements.txt, then run: python scripts/build-site.py _site
"""
import argparse
import gzip
from http import HTTPStatus
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

from jinja2 import Environment, StrictUndefined

ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "docs"
GITHUB = "https://github.com/pclemente/fastrust-api"

def portable_links(text, source):
    """Keep repo-relative Markdown useful both on GitHub and on Pages."""
    def rewrite(m):
        url = m[1]
        if url.startswith(("#", "/")) or ":" in url:
            return m[0]
        name, sep, fragment = url.partition("#")
        target = (source.parent / name).resolve()
        if target.is_relative_to(DOCS) and source.is_relative_to(DOCS):
            return m[0]
        if not target.is_relative_to(ROOT) or not target.exists():
            raise ValueError(f"{source.relative_to(ROOT)} links to missing file {url}")
        kind = "tree" if target.is_dir() else "blob"
        return f"]({GITHUB}/{kind}/main/{target.relative_to(ROOT)}{sep}{fragment})"
    # Code samples can contain Markdown syntax of their own.
    parts = re.split(r"(^```[^\n]*\n[\s\S]*?^```\s*$)", text, flags=re.M)
    return "".join(part if i % 2 else re.sub(r"\]\(([^\s()]+)\)", rewrite, part) for i, part in enumerate(parts))

def build_comparison(out):
    """Render each paired response at a URL that works without JavaScript."""
    out.mkdir(exist_ok=True)
    data = json.loads((ROOT / "conformance/print-jobs.json").read_text())
    env = Environment(autoescape=True, undefined=StrictUndefined)
    template = env.from_string((ROOT / "site/compare.html").read_text())
    for name, job in data["jobs"].items():
        filename = "index.html" if name == "quoted" else name + ".html"
        page = template.render(name=name, job=job, fastapi=data["fastapi"],
                               fastrust=data["fastrust"], status=HTTPStatus)
        (out / filename).write_text(page)


def build(out, rustdoc):
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        contents = tmp / "docs"
        shutil.copytree(DOCS, contents, ignore=shutil.ignore_patterns("media"))
        for page in contents.rglob("*.md"):
            source = DOCS / page.relative_to(contents)
            page.write_text(portable_links(source.read_text(), source))
        # Add the guide's metadata to the staged copies only. The original
        # READMEs also appear on GitHub and crates.io.
        for name, source, description in [
            ("transports.md", ROOT / "examples/transports/README.md",
             "Try a Rust form, a file upload, server-sent events and a WebSocket in one browser demo. See how each request reaches axum."),
            ("cli.md", ROOT / "crates/fastrust-cli/README.md",
             "Install the FastRust CLI, choose a Cargo binary and run it with hot reload. See what happens when a build fails."),
        ]:
            body = portable_links(source.read_text(), source)
            (contents / name).write_text(f"---\ndescription: {description}\n---\n\n{body}")
        shutil.copytree(ROOT / "docs-site/assets", contents / "assets")
        shutil.copytree(ROOT / "docs-site/overrides", tmp / "overrides")
        config = tmp / "mkdocs.yml"
        config.write_text((ROOT / "docs-site/mkdocs.yml").read_text())
        subprocess.run([sys.executable, "-m", "mkdocs", "build", "--strict", "-f", str(config),
                        "-d", str(out / "guide")], check=True)
    if not rustdoc:
        subprocess.run(["cargo", "doc", "--locked", "--all-features", "--no-deps", "-p", "fastrust-api",
                        "-p", "fastrust-macros"], cwd=ROOT, check=True)
        rustdoc = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "doc"
    if not (rustdoc / "fastrust/index.html").is_file():
        raise ValueError("The Rust API reference was not generated")
    shutil.copytree(rustdoc, out / "rust", dirs_exist_ok=True)
    for page in ("index.html", "reference.html", "home.css"):
        shutil.copyfile(ROOT / "site" / page, out / page)
    build_comparison(out / "compare")
    shutil.copyfile(DOCS / "openapi.json", out / "openapi.json")
    for image in ("social-card.png", "quoted-count.png"):
        shutil.copyfile(DOCS / "media" / image, out / image)
    assets = ROOT / "crates/fastrust/assets"
    (out / "redoc.js").write_bytes(gzip.decompress((assets / "redoc.standalone.js.gz").read_bytes()))
    shutil.copytree(assets / "licenses", out / "licenses", dirs_exist_ok=True)

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("--rustdoc", type=Path, help="existing Cargo doc directory, e.g. target/doc")
    args = parser.parse_args()
    build(args.out.resolve(), args.rustdoc)
