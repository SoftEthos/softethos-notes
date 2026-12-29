"""Exercise the real welcome and notebook pages while stubbing only native window/dialog calls."""
import os
from pathlib import Path
from playwright.sync_api import sync_playwright, expect

ui = Path(__file__).resolve().parents[1] / "notes-desktop/ui/index.html"
with sync_playwright() as p:
    browser = p.chromium.launch(executable_path=os.getenv("CHROMIUM"))
    page = browser.new_page()
    page.set_default_timeout(4000)
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.add_init_script("""
        window.trace = []
        const name = 'Long View — Tax season & <draft>'
        const file = '/Documents/' + 'Long folder '.repeat(15) + '/' + name + '.bnotes'
        window.book = {name, path:'/home/user'+file, display:'~'+file}

        window.calls = []
        window.__TAURI__ = {
          window: {getCurrentWindow:()=>({
            onCloseRequested:async()=>{}
          })},
          core: {invoke: async (cmd,args)=>{
            trace.push([cmd,args])
            if(cmd==='notebook_location')return book
            if(cmd==='show_in_files'||cmd==='copy_file_path'){
              if(window.fail)throw 'Unavailable <check path>'
              return
            }
            if(cmd==='choose_notebook'){
              calls.push(args)
              if(window.fail)throw 'Already exists <no overwrite>'
              return await new Promise(resolve=>window.finish=resolve)
            }
            if(cmd==='notes' && args.request.op==='list')return {items:[],total:0,as_of:0}
            throw Error(cmd)
          }}
        }
    """)
    start = ui.with_name("start.html").as_uri()
    loc = page.locator
    page.goto(start)
    assert page.title() == "SoftEthos Notes"
    expect(page.locator("h1")).to_contain_text("SoftEthos Notes")
    assert page.evaluate("trace") == []
    expect(loc("button")).to_have_count(2)
    for width in (1060, 370):
        page.set_viewport_size({"width": width, "height": 480})
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        for action in ("New Notebook", "Open Notebook"):
            expect(page.get_by_role("button", name=action)).to_be_in_viewport()
    page.keyboard.press("Control+Shift+n")
    expect(loc("#openBook")).to_be_disabled()
    page.keyboard.press("Control+o")
    assert page.evaluate("calls") == [{"create": True}]
    page.evaluate("finish(false)")
    expect(loc("#newBook")).to_be_focused()
    page.evaluate("window.fail=true")
    loc("#openBook").click()
    expect(loc("#startError")).to_have_text("Already exists <no overwrite>")
    expect(loc("#openBook")).to_be_enabled()
    page.evaluate("window.fail=false")
    page.keyboard.press("Control+o")
    expect(loc("#startError")).to_be_hidden()
    assert page.evaluate("calls") == [{"create": n} for n in [True, False, False]]
    page.evaluate("finish(true)")
    page.wait_for_url(ui.as_uri())
    expect(loc("#write")).to_be_visible()
    book = page.evaluate("book")
    assert page.title().startswith(book["name"] + " — SoftEthos Notes")
    assert loc("#location bdi").text_content() == book["display"]
    expect(loc("#location")).to_have_attribute("title", book["path"])
    expect(loc('#home span')).to_have_text('Long View — Tax season & <draft>')
    for width in (1060, 871, 621, 620, 370):
        page.set_viewport_size({'width': width, 'height': 480})
        assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
        for name in ('New Notebook', 'Open Notebook'):
            expect(page.get_by_role('button', name=name)).to_be_in_viewport()
    loc('#write').fill('Unsent text')
    loc('#location').press('Enter')
    expect(loc('#showInFiles')).to_be_focused()
    assert loc('#fullPath').text_content() == book['path']
    assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
    expect(loc('#copyPath')).to_be_in_viewport()
    page.keyboard.press('Tab')
    expect(loc('#copyPath')).to_be_focused()
    page.keyboard.press('Enter')
    expect(loc('#locationStatus')).to_have_text('File path copied')
    page.keyboard.press('Escape')
    expect(loc('#locationPanel')).to_be_hidden()
    expect(loc('#location')).to_be_focused()
    loc('#location').click()
    page.evaluate('window.fail=true')
    loc('#showInFiles').click()
    expect(loc('#locationStatus')).to_have_text('Unavailable <check path>')
    page.evaluate('window.fail=false')
    loc('#showInFiles').click()
    expect(loc('#locationPanel')).to_be_hidden()
    assert page.evaluate("trace.filter(([cmd])=>cmd!=='notes')") == [
        ['notebook_location', {}], ['copy_file_path', {}], ['show_in_files', {}], ['show_in_files', {}]
    ]
    loc('#location').click()
    loc('#write').focus()
    expect(loc('#locationPanel')).to_be_hidden()
    expect(loc('#write')).to_have_value('Unsent text')
    loc('#write').press('Control+Shift+n')
    expect(loc('#openBook')).to_be_disabled()
    page.keyboard.press('Control+o')
    assert page.evaluate("calls") == [{"create": True}]
    page.evaluate("finish()")
    expect(loc('#openBook')).to_be_enabled()
    loc('#openBook').click()
    expect(loc('#newBook')).to_be_disabled()
    page.evaluate('finish()')
    expect(loc('#newBook')).to_be_enabled()
    page.evaluate('window.fail=true')
    loc('#newBook').click()
    expect(loc('#bookError')).to_contain_text('Already exists <no overwrite>')
    loc('#bookError button').click()
    expect(loc('#bookError')).to_be_hidden()
    page.keyboard.press('Control+o')
    expect(loc('#bookError')).to_be_visible()
    assert page.evaluate("calls") == [{"create": n} for n in [True, False, True, False]]
    expect(loc('#write')).to_have_value('Unsent text')
    page.keyboard.press('Control+n')
    expect(loc('#write')).to_be_focused()
    assert len(page.evaluate("calls")) == 4
    assert not errors, errors
    browser.close()
    print("PASS  Welcome, location actions, title, narrow display, buttons, keybindings, selection lock and draft retention")
