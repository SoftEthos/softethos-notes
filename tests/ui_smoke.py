"""Run the desktop front end against a disposable real Rust SQLite store.
Requires Python 3, Playwright and Chromium. No HTTP server, browser profile
or installed Tauri runtime is used. The IPC boundary has its own Rust test.
"""
import json
import os
from pathlib import Path
import subprocess
import tempfile

from playwright.sync_api import sync_playwright, expect

ROOT = Path(__file__).resolve().parents[1]
CLI = os.getenv("NOTES_CLI", str(ROOT / "target/release/notes"))
OUT = os.getenv("NOTES_TEST_SHOTS")

with tempfile.TemporaryDirectory() as d, sync_playwright() as p:
    cli = [CLI, "--db", str(Path(d) / "only-for-this-test.db"), "--actor", "You"]

    def request(command, payload):
        assert command == "notes"
        data = subprocess.run(cli + ["request"],
            input=json.dumps(payload["request"]),
            capture_output=True, text=True, check=False)
        if data.returncode:
            raise RuntimeError(data.stderr)
        return json.loads(data.stdout)

    browser = p.chromium.launch(executable_path=os.getenv("CHROMIUM"))
    page = browser.new_page(viewport=dict(width=1060, height=760))
    page.set_default_timeout(3500)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.expose_function("localInvoke", request)
    page.add_init_script("window.__TAURI__={core:{invoke:window.localInvoke}}")
    page.goto((ROOT / "notes-desktop/ui/index.html").as_uri())
    loc = page.locator

    def snap(name):
        if OUT:
            page.screenshot(path=str(Path(OUT)/(name + ".png")))
    def click(css):
        loc(css).click()
    def enter(text):
        loc("#write").fill(text)
        loc("#write").press("Enter")
        expect(loc("#write")).to_have_value("")
        expect(loc("#write")).to_be_focused()
    def open_id(n):
        click('#feed [data-id="%s"]' % n)
        expect(loc("#current")).to_be_visible()
    def expect_count(count):
        expect(loc("#feed .row")).to_have_count(count)

    def drain():
        page.evaluate("window.drainNotes()")

    def other_writer(lines, parent=None):
        args = ["--parent", str(parent)] if parent else []
        subprocess.run(cli + ["capture"] + args, check=True, capture_output=True,
                       input="".join(line + "\n" for line in lines), text=True)

    try:
        expect(loc("#write")).to_be_focused()
        expect(loc(".blank")).to_be_visible()
        snap("empty")
        for name in ["Jane Smith", "February availability", "Dishwasher repair", "Alex Rivera"]:
            enter(name)
        expect_count(4)
        snap("home")
        loc("#write").fill("Next name")
        open_id(1)
        expect(loc("#current h1")).to_have_text("Jane Smith")
        expect(loc("#write")).to_be_focused()
        expect(loc("#write")).to_have_value("")
        # Several Enter presses before any IPC replies.
        lines = ["Interested in May – December", "Sent contracts", "Passed background check",
                 "Paid reserve", "Paid the rest", "Arrived", "Broke a dish",
                 "Replacement dish bought for $22", "Sent bill for month 2", "Paid for month 2"]
        page.evaluate("""lines => {
            const field = document.querySelector('#write')
            for (const line of lines) {
                field.value = line
                field.dispatchEvent(new KeyboardEvent('keydown', {key:'Enter', bubbles:true}))
            }
        }""", lines)
        drain()
        expect(loc("article .body")).to_have_text(lines)
        expect(loc("article button, #feed textarea, [contenteditable]")).to_have_count(0)
        expect(loc("#feed article:last-child")).to_be_in_viewport()
        snap("jane")
        page.set_viewport_size(dict(width=365, height=690))
        expect(loc("#write")).to_be_in_viewport()
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        page.keyboard.press("Control+r")
        loc("#feed").evaluate("feed => feed.scrollTop=feed.scrollHeight")
        expect(loc("#feed article:last-child")).to_be_in_viewport()
        snap("narrow")
        page.set_viewport_size(dict(width=1060, height=760))
        loc("#write").fill("Incomplete")
        loc("#write").press("Shift+Enter")
        for setting in ({"isComposing": True}, {"keyCode": 229}, {"repeat": True}):
            loc("#write").dispatch_event("keydown", dict(key="Enter", **setting))
        expect(loc("#write")).to_have_value("Incomplete\n")
        click("#back")
        expect(loc("#write")).to_have_value("Next name")
        expect_count(4)
        expect(loc("#feed")).not_to_contain_text("Broke a dish")
        expect(loc('[data-id="1"] small')).to_contain_text("10 entries")
        snap("notes")
        page.keyboard.press("Control+k")
        expect(loc("#search")).to_be_focused()
        loc("#search").fill("dish")
        expect_count(3)
        expect(loc("#feed .parent")).to_have_text(["Jane Smith", "Jane Smith"])
        expect(loc("#capture")).to_be_hidden()
        snap("search")
        open_id(11)
        expect(loc("#current h1")).to_have_text("Jane Smith")
        expect(loc(".hit")).to_contain_text("Broke a dish")
        expect(loc("#write")).to_have_value("Incomplete\n")
        page.keyboard.press("Escape")
        expect(loc("#search")).to_have_value("dish")
        expect_count(3)
        click("#back")
        expect_count(4)
        open_id(1)

        # A failed delivery must remain separate from both ongoing drafts.
        page.evaluate("""() => {
            const api=window.__TAURI__.core, orig=api.invoke
            api.invoke=(cmd,args)=>{
                if(args.request.op!=='add')return orig(cmd,args)
                api.invoke=orig
                return new Promise((resolve,reject)=>{window.failRpc=()=>reject('Save failed')})
            }
        }""")
        enter("Last payment received")
        loc("#write").fill("Another entry to finish")
        assert page.evaluate("window.hasPendingNotes()")
        page.keyboard.press("Control+n")
        expect(loc("#write")).to_have_value("Next name")
        page.evaluate("window.failRpc()")
        drain()
        click("#review")
        expect(loc("#draft")).to_have_value("Last payment received")
        click("#retry")
        drain()
        assert not page.evaluate("window.hasPendingNotes()")
        expect(loc("#write")).to_have_value("Next name")
        expect(loc('[data-id="1"] small')).to_contain_text("11 entries")
        open_id(1)
        expect(loc("#write")).to_have_value("Another entry to finish")
        expect(loc("#feed article:last-child")).to_contain_text("Last payment received")
        # An older hit must be visible even if surrounded by hundreds of other entries.
        other_writer((f"Entry {i}" for i in range(130)), parent=1)
        loc("#search").fill("reserve")
        expect_count(1)
        click("#feed .row")
        expect(loc(".hit")).to_contain_text("Paid reserve")
        expect(loc(".hit mark")).to_be_in_viewport()
        # Another writer and a focus change must not shift a page boundary.
        other_writer(["Entry 130"], parent=1)
        page.evaluate("window.dispatchEvent(new Event('focus'))")
        click("#next")
        expect(loc("#count")).to_have_text("42–91 of 141")
        expect(loc("article .body")).to_have_text([f"Entry {i}" for i in range(30, 80)])
        click("#prev")
        expect(loc("#count")).to_have_text("1–41 of 141")
        enter("<b>Still under Jane</b>")
        expect(loc("#feed article:last-child .body")).to_have_text("<b>Still under Jane</b>")
        expect(loc("#feed article:last-child")).to_be_in_viewport()
        expect(loc("#count")).to_have_text("94–143 of 143")
        click("#home")
        expect_count(4)
        # Home and search retain their positions through a round trip into a note.
        other_writer(f"Visit {i}" for i in range(53))
        click("#home")
        expect(loc("#count")).to_have_text("1–50 of 57")
        other_writer(["Visit 53"])
        click("#next")
        expect(loc("#count")).to_have_text("51–57 of 57")
        expect(loc("#feed .body").first).to_have_text("Visit 2")
        loc("#feed .row").first.click()
        other_writer(["Visit 54"])
        click("#back")
        expect(loc("#count")).to_have_text("51–57 of 57")
        click("#prev")
        expect(loc("#feed .body").first).to_have_text("Visit 52")
        page.keyboard.press("Control+r")
        expect(loc("#feed .body").first).to_have_text("Visit 54")
        loc("#search").fill("Visit")
        expect(loc("#count")).to_have_text("1–50 of 55")
        other_writer(["Visit 55"])
        click("#next")
        expect(loc("#feed .body")).to_have_text([f"Visit {i}" for i in range(4, -1, -1)])
        loc("#feed .row").first.click()
        click("#back")
        expect(loc("#count")).to_have_text("51–55 of 55")
        click("#prev")
        expect(loc("#feed .body").first).to_have_text("Visit 54")
        click("#home")
        expect(loc("#feed .body").first).to_have_text("Visit 55")
        # Out of order replies must not replace the active search results.
        page.evaluate("""() => {
            const api=window.__TAURI__.core, orig=api.invoke
            api.invoke=async(cmd,args)=>{
                const data=await orig(cmd,args)
                if(args.request.q==='Alex')
                    await new Promise(resolve=>window.releaseSearch=resolve)
                return data
            }
        }""")
        loc("#search").fill("Alex")
        page.wait_for_function("!!window.releaseSearch")
        loc("#search").fill("February")
        expect(loc("#feed .body")).to_have_text(["February availability"])
        page.evaluate("window.releaseSearch()")
        expect(loc("#feed .body")).to_have_text(["February availability"])
        assert not errors, errors
        print("PASS  Desktop capture, flat entries, search, paging, drafts, save recovery and IME")
    finally:
        browser.close()
