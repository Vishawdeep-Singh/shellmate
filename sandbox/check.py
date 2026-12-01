"""Proves the jelly's computer works: files in /workspace, and a browser that can open a real page."""

from pathlib import Path

from playwright.sync_api import sync_playwright

OUT = Path("/workspace/out")


def main() -> None:
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch()
        page = browser.new_page()
        page.goto("https://example.com")
        title = page.title()
        page.screenshot(path=str(OUT / "check.png"))
        browser.close()
    (OUT / "check.txt").write_text(f"browser opened: {title}\n")
    print(f"ok: browser opened '{title}', files saved in {OUT}")


if __name__ == "__main__":
    main()
