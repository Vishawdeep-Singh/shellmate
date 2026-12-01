"""The jelly's web browser: one Chromium that stays open between the agent's steps.

`browser.py <hex-encoded JSON request>` sends one action to the browser service, starting it on first use,
and prints what it did in plain words ("Did: Clicked “Sign in”"), then the page: its title, every element the
agent can use with an id like e12, and the visible text. Every action also saves a screenshot to SCREENSHOT, which
the app shows live; for `look` the agent sees it too.
"""

import json
import os
import socket
import socketserver
import subprocess
import sys
import time
from pathlib import Path

SOCKET = "/tmp/jelly-browser.sock"
SCREENSHOT = Path("/workspace/.browser/look.jpg")
LOG = "/tmp/jelly-browser.log"
MAX_ITEMS = 150
MAX_TEXT = 6000
USER_AGENT = (
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36"
)

LIST_ELEMENTS = """
({ maxItems, maxText }) => {
  const selector = 'a[href], button, input, textarea, select, summary, [role=button], [role=link], [role=tab], '
    + '[role=option], [role=checkbox], [role=radio], [role=combobox], [role=menuitem], [role=textbox], '
    + '[contenteditable=true], [onclick]';
  document.querySelectorAll('[data-jelly-id]').forEach((el) => el.removeAttribute('data-jelly-id'));
  const tagRoles = { A: 'link', BUTTON: 'button', TEXTAREA: 'textbox', SELECT: 'dropdown', SUMMARY: 'button' };
  const items = [];
  for (const el of document.querySelectorAll(selector)) {
    if (items.length >= maxItems) break;
    const box = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    if (box.width === 0 || box.height === 0 || style.visibility === 'hidden' || style.display === 'none') continue;
    if (el.tagName === 'INPUT' && el.type === 'hidden') continue;
    const id = 'e' + (items.length + 1);
    el.setAttribute('data-jelly-id', id);
    const role = el.getAttribute('role') || tagRoles[el.tagName] || (el.tagName === 'INPUT' ? (el.type || 'text') + ' field' : el.tagName.toLowerCase());
    const name = (el.getAttribute('aria-label') || el.innerText || el.getAttribute('title') || el.getAttribute('alt') || '')
      .replace(/\\s+/g, ' ').trim().slice(0, 80);
    const isTick = el.type === 'checkbox' || el.type === 'radio';
    const typed = !isTick && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA') ? (el.value || '') : '';
    items.push({
      id, role, name,
      placeholder: el.getAttribute('placeholder') || '',
      value: typed.slice(0, 40),
      checked: isTick ? el.checked : null,
      below: box.top > innerHeight,
    });
  }
  const text = (document.body ? document.body.innerText : '').replace(/\\n{3,}/g, '\\n\\n').slice(0, maxText);
  return { items, text };
}
"""


def describe(page) -> str:
    listing = page.evaluate(LIST_ELEMENTS, {"maxItems": MAX_ITEMS, "maxText": MAX_TEXT})
    lines = [f"Page: {page.title()}", f"Address: {page.url}", "", "Things you can use (target them by id):"]
    for item in listing["items"]:
        line = f"[{item['id']}] {item['role']}"
        if item["name"]:
            line += f' "{item["name"]}"'
        if item["placeholder"]:
            line += f' (hint: "{item["placeholder"]}")'
        if item["value"]:
            line += f' value="{item["value"]}"'
        if item["checked"] is not None:
            line += " (ticked)" if item["checked"] else " (not ticked)"
        if item["below"]:
            line += " (further down)"
        lines.append(line)
    if not listing["items"]:
        lines.append("(nothing to click or type into)")
    lines += ["", "Visible text:", listing["text"] or "(no text)"]
    return "\n".join(lines)


def settle(page) -> None:
    try:
        page.wait_for_load_state("networkidle", timeout=4000)
    except Exception:
        pass
    time.sleep(0.4)


def element(page, request: dict):
    target = request.get("target")
    if not target:
        raise ValueError("this action needs a target: the id of an element from the last page listing, like e12")
    found = page.locator(f'[data-jelly-id="{target}"]')
    if found.count() == 0:
        raise ValueError(f"there is no element {target} on the page now; read the page again for fresh ids")
    return found.first


def name_of(field) -> str:
    name = field.evaluate(
        "el => (el.getAttribute('aria-label') || el.innerText || el.getAttribute('placeholder')"
        " || el.getAttribute('title') || el.value || '').replace(/\\s+/g, ' ').trim()"
    )
    return f"“{name[:50]}”" if name else "something on the page"


def site_of(url: str) -> str:
    host = url.split("://", 1)[-1].split("/", 1)[0]
    return host.removeprefix("www.")


def type_into(page, request: dict) -> str:
    field = element(page, request)
    text = request.get("text") or ""
    field.click(timeout=10000)
    # Custom boxes (like a flight site's "Where from?") often move focus to a real input after the click, so type
    # into whatever has focus instead of insisting the clicked element is an input.
    page.keyboard.press("ControlOrMeta+A")
    page.keyboard.press("Backspace")
    page.keyboard.type(text, delay=30)
    if request.get("key"):
        page.keyboard.press(request["key"])
    return f"Typed “{text}”"


def perform(page, request: dict) -> str:
    """Does one action and returns what happened, in words a non-technical person understands."""
    action = request.get("action")
    if action == "open":
        url = request.get("url") or ""
        if not url:
            raise ValueError("open needs a url")
        if "://" not in url:
            url = "https://" + url
        page.goto(url, wait_until="domcontentloaded", timeout=30000)
        return f"Opened {site_of(page.url)}"
    if action == "click":
        field = element(page, request)
        name = name_of(field)
        field.click(timeout=10000)
        return f"Clicked {name}"
    if action == "type":
        return type_into(page, request)
    if action == "press":
        key = request.get("key") or "Enter"
        page.keyboard.press(key)
        return f"Pressed {key}"
    if action == "scroll":
        is_up = request.get("text") == "up"
        page.mouse.wheel(0, -700 if is_up else 700)
        return "Scrolled up" if is_up else "Scrolled down"
    if action == "back":
        page.go_back(wait_until="domcontentloaded", timeout=30000)
        return "Went back"
    if action == "read":
        return f"Read {site_of(page.url)}"
    if action == "look":
        return f"Looked at {site_of(page.url)}"
    raise ValueError(f"unknown action {action}; use open, click, type, press, scroll, back, read or look")


def run(page, request: dict) -> str:
    did = perform(page, request)
    settle(page)
    SCREENSHOT.parent.mkdir(parents=True, exist_ok=True)
    page.screenshot(path=str(SCREENSHOT), type="jpeg", quality=55)
    if request.get("action") == "look":
        return f"Did: {did}\nAddress: {page.url}\nThe screenshot follows."
    return f"Did: {did}\n{describe(page)}"


def serve() -> None:
    from playwright.sync_api import sync_playwright

    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(args=["--disable-blink-features=AutomationControlled"])
        context = browser.new_context(
            user_agent=USER_AGENT, viewport={"width": 1280, "height": 800}, locale="en-US"
        )
        context.add_init_script("Object.defineProperty(navigator, 'webdriver', { get: () => undefined })")
        page = context.new_page()

        class Handler(socketserver.StreamRequestHandler):
            def handle(self) -> None:
                nonlocal page
                request = json.loads(self.rfile.readline())
                if page.is_closed():
                    page = context.new_page()
                try:
                    reply = {"ok": True, "text": run(page, request)}
                except Exception as error:
                    reply = {"ok": False, "text": f"{type(error).__name__}: {error}".splitlines()[0]}
                self.wfile.write((json.dumps(reply) + "\n").encode())

        if os.path.exists(SOCKET):
            os.remove(SOCKET)
        with socketserver.UnixStreamServer(SOCKET, Handler) as server:
            server.serve_forever()


def connect() -> socket.socket:
    for attempt in range(2):
        try:
            client = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            client.connect(SOCKET)
            return client
        except OSError:
            if attempt == 1:
                break
            with open(LOG, "ab") as log:
                subprocess.Popen(
                    [sys.executable, __file__, "--serve"], stdout=log, stderr=log, start_new_session=True
                )
            deadline = time.time() + 20
            while time.time() < deadline and not os.path.exists(SOCKET):
                time.sleep(0.2)
            time.sleep(0.3)
    raise RuntimeError(f"the browser did not start; see {LOG}")


def send(request: dict) -> int:
    client = connect()
    client.settimeout(90)
    client.sendall((json.dumps(request) + "\n").encode())
    reply = b""
    while not reply.endswith(b"\n"):
        piece = client.recv(65536)
        if not piece:
            break
        reply += piece
    answer = json.loads(reply)
    print(answer["text"])
    return 0 if answer["ok"] else 1


if __name__ == "__main__":
    if sys.argv[1:] == ["--serve"]:
        serve()
    else:
        sys.exit(send(json.loads(bytes.fromhex(sys.argv[1]))))
