"""Check the built site under a Pages-style prefix, then use it like a reader."""
import argparse
from functools import partial
from html.parser import HTMLParser
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import threading
from urllib.parse import unquote, urljoin, urlsplit

BASE = "https://pclemente.github.io/fastrust-api/"

class Links(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.targets = []
        self.ids = set()
        self.meta = {}
    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if "id" in attrs:
            self.ids.add(attrs["id"])
        if tag == "meta":
            self.meta[attrs.get("name") or attrs.get("property")] = attrs.get("content")
            if attrs.get("property") == "og:image" and attrs.get("content"):
                self.targets.append(attrs["content"])
        if tag in {"a","link","script","img","source"}:
            link = attrs.get("href") or attrs.get("src")
            if link: self.targets.append(link)

def check_files(site):
    pages = [site / "index.html", site / "reference.html",
             *sorted((site / "guide").rglob("*.html")), *sorted((site / "compare").glob("*.html"))]
    cache = {}
    def read(page):
        if page not in cache:
            html = Links()
            html.feed(page.read_text())
            cache[page] = html
        return cache[page]
    errors = []
    descriptions = {}
    for page in pages:
        url = BASE + page.relative_to(site).as_posix()
        if page.name == "index.html" or page.parent == site / "compare":
            meta = read(page).meta
            description = meta.get("description")
            if not description or not meta.get("og:description"):
                errors.append(f"{page}: missing page or share description")
            elif description in descriptions:
                errors.append(f"{page}: same description as {descriptions[description]}")
            else:
                descriptions[description] = page
            if page.parent != site and meta.get("og:description") != description:
                errors.append(f"{page}: sharing preview differs from the guide description")
            if meta.get("og:url") != url.removesuffix("index.html"):
                errors.append(f"{page}: incorrect share URL")
            if not meta.get("og:image"):
                errors.append(f"{page}: missing preview image")
        for raw in read(page).targets:
            target = urlsplit(urljoin(url,raw))
            if target.netloc != "pclemente.github.io": continue
            if not target.path.startswith("/fastrust-api/"):
                errors.append(f"{page.name}: outside project mount: {raw}")
                continue
            rel = unquote(target.path[len("/fastrust-api/"):])
            path = site / rel
            if path.is_dir(): path = path / "index.html"
            if not path.is_file():
                errors.append(f"{page.relative_to(site)}: missing {raw}")
            elif target.fragment and path.suffix == ".html" and unquote(target.fragment) not in read(path).ids:
                errors.append(f"{page.relative_to(site)}: missing anchor {raw}")
    if errors: raise SystemExit("\n".join(errors))
    assert (site/"rust/fastrust/struct.FastRust.html").is_file()
    search = json.loads((site/"guide/search/search_index.json").read_text())
    assert any("Request" in d["text"] and "rush" in d["text"] for d in search["docs"])
    print(f"Checked links and anchors from {len(pages)} HTML pages and {len(descriptions)} page previews.")

class LocalSite(SimpleHTTPRequestHandler):
    def log_message(self,*args): pass
    def translate_path(self, path):
        prefix="/fastrust-api/"
        parsed=urlsplit(path)
        if not parsed.path.startswith(prefix):
            return str(Path(self.directory)/"no-such-mount")
        return super().translate_path("/"+parsed.path[len(prefix):])

def check_comparison(page):
    records = Path(__file__).resolve().parents[1] / "conformance/print-jobs.json"
    snapshot = json.loads(records.read_text())
    jobs = snapshot["jobs"]
    page.get_by_role("link", name="Compare FastAPI responses").click()
    assert page.url.endswith("/compare/")
    assert page.locator(".cases a").count() == len(jobs)
    for name, job in jobs.items():
        href = "./" if name == "quoted" else name + ".html"
        link = page.locator(f'.cases a[href="{href}"]')
        link.click()
        assert link.get_attribute("aria-current") == "page"
        assert page.locator(".request code").text_content() == job["request"]["body"]
        assert job["request"]["content_type"] in page.locator(".request").inner_text()
        for label, key, version in [("FastAPI", "python", snapshot["fastapi"]),
                                    ("FastRust API", "rust", snapshot["fastrust"])]:
            reply = page.get_by_role("region", name=label + " response", exact=True)
            assert reply.locator("small").inner_text() == version
            assert reply.locator("strong").inner_text().split()[0] == str(job[key]["status"])
            assert json.loads(reply.locator("code").text_content()) == job[key]["body"]
        assert page.evaluate("document.documentElement.scrollWidth <= window.innerWidth")


def check_browser(site):
    from playwright.sync_api import sync_playwright
    with ThreadingHTTPServer(("127.0.0.1",0),partial(LocalSite,directory=str(site))) as server, sync_playwright() as p:
        threading.Thread(target=server.serve_forever,daemon=True).start()
        origin=f"http://127.0.0.1:{server.server_port}"
        home=origin+"/fastrust-api/"
        browser=p.chromium.launch(executable_path=os.environ.get("BROWSER_EXECUTABLE"))
        try:
            page=browser.new_page(viewport={"width":1280,"height":850})
            # The manual, search index and sample reference work without external assets.
            page.route("**/*",lambda r: r.continue_() if r.request.url.startswith((origin+"/","data:","blob:")) else r.abort())
            page.goto(home)
            check_comparison(page)
            page.goto(home)
            page.get_by_role("link", name="development server").click()
            page.get_by_role("heading", name="FastRust CLI").wait_for()
            page.goto(home)
            demo = page.get_by_role("complementary", name="Print shop example")
            assert demo.get_by_text("GET /stock/paper").is_visible()
            demo.get_by_text("MCP tool", exact=True).click()
            assert demo.get_by_text("structuredContent").is_visible()
            assert not demo.get_by_text("GET /stock/paper").is_visible()
            assert json.loads(demo.locator(".tool pre").last.inner_text()) == {"available": 5}
            demo.get_by_role("radio", name="MCP tool").press("ArrowLeft")
            assert demo.get_by_text("GET /stock/paper").is_visible()
            assert json.loads(demo.locator(".http pre").last.inner_text()) == {"available": 5}
            project = demo.get_by_role("link", name="Download ZIP").get_attribute("href")
            assert project and project.endswith(".zip")
            demo.get_by_role("link", name="Run this example").click()
            page.get_by_role("heading", name="Serve a stock lookup", exact=False).wait_for()
            assert page.get_by_role("link", name="Download the Rust project").get_attribute("href") == project
            page.goto(home)
            page.get_by_role("link",name="Build your first endpoint").click()
            page.get_by_role("heading",name="Your first endpoint",exact=False).wait_for()
            search=page.locator('[data-md-component="search-query"]')
            search.click()
            search.press_sequentially("Base64Bytes", delay=70)
            result=page.locator('[data-md-component="search-result"] a').filter(has_text="Send binary data").first
            result.click()
            page.get_by_role("heading",name="Send binary data",exact=False).wait_for()
            page.goto(home+"reference.html")
            page.get_by_role("heading",name="Price a print run.").first.wait_for()
            page.goto(home+"rust/fastrust/struct.FastRust.html")
            page.locator('[id="method.route"]').wait_for()
            mobile=browser.new_page(viewport={"width":390,"height":844},is_mobile=True,has_touch=True)
            mobile.goto(home)
            check_comparison(mobile)
            mobile.goto(home)
            mobile.get_by_text("MCP tool", exact=True).tap()
            assert mobile.get_by_text("structuredContent", exact=True).is_visible()
            assert mobile.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
            mobile.get_by_role("link", name="Build your first endpoint").tap()
            mobile.get_by_role("heading", name="Your first endpoint", exact=False).wait_for()
            mobile.locator('label[for="__drawer"]').filter(visible=True).first.click()
            mobile.locator('.md-nav--primary').get_by_role("link",name="Model a request",exact=True).first.click()
            mobile.get_by_role("heading",name="Model a request",exact=False).wait_for()
            assert mobile.evaluate("document.documentElement.scrollWidth <= window.innerWidth")
            print("Browser passed: five request comparisons, tutorial, offline search, sample API, Rust reference and mobile navigation.")
        finally:
            browser.close()
            server.shutdown()

if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("site",type=Path)
    parser.add_argument("--browser",action="store_true")
    parser.add_argument("--serve",type=int,metavar="PORT",help="preview the checked site under its GitHub Pages URL prefix")
    args=parser.parse_args()
    check_files(args.site.resolve())
    if args.browser: check_browser(args.site.resolve())
    if args.serve is not None:
        with ThreadingHTTPServer(("127.0.0.1", args.serve), partial(LocalSite, directory=str(args.site.resolve()))) as server:
            print(f"Preview: http://127.0.0.1:{server.server_port}/fastrust-api/guide/", flush=True)
            try:
                server.serve_forever()
            except KeyboardInterrupt:
                pass
