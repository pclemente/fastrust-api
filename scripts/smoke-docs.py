"""Browser-level regression for both bundled documentation viewers.

Run with a starter server already listening; see the CI workflow for setup.
"""
import os
import sys
from playwright.sync_api import sync_playwright

base = sys.argv[1].rstrip("/") if len(sys.argv) > 1 else "http://127.0.0.1:8000"
with sync_playwright() as p:
    browser = p.chromium.launch(executable_path=os.environ.get("BROWSER_EXECUTABLE"))
    page = browser.new_page()
    remote = []
    # No CDN or online validator is needed to load the API reference.
    def local_only(route):
        if route.request.url.startswith(base + "/") or route.request.url.startswith(("data:", "blob:")):
            route.continue_()
        else:
            remote.append(route.request.url)
            route.abort()

    page.route("**/*", local_only)
    page.goto(base + "/docs")
    page.get_by_role("heading", name="Print shop").first.wait_for()
    page.get_by_role("button", name="POST /quotes", exact=False).first.click()
    page.get_by_role("button", name="Try it out").click()
    page.locator("textarea").fill('{"copies":3}')
    page.get_by_role("button", name="Execute", exact=True).click()
    page.locator(".live-responses-table").get_by_text("1350", exact=False).first.wait_for()
    print("Swagger UI rendered the contract and executed POST /quotes.")
    page.goto(base + "/redoc")
    page.get_by_role("heading", name="Price a print run.").first.wait_for()
    print("ReDoc rendered the same operation.")
    assert not remote, f"Unexpected external docs requests: {remote}"
    browser.close()
