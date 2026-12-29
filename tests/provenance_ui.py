"""Exercise provenance in the compiled notebook UI with scripted native replies."""
import os
from pathlib import Path
from playwright.sync_api import sync_playwright, expect

root = Path(__file__).resolve().parents[1]
ui = root / 'notes-desktop/ui/index.html'
bridge = """
const a = '0123456789' + 'a'.repeat(22)
const b = '0123456789' + 'b'.repeat(22)
const first = {id:1, text:'June', actor:'Enki', created_at:'2027-03-14T07:05:00.000Z',
    method:'MCP', session_id:a, child_count:1, parent_id:null, parent_text:null}
const second = {...first, id:2, text:'Other', actor:'Unknown', child_count:0,
    created_at:'2026-06-12T14:00:00.000Z', method:'Desktop', session_id:'d'.repeat(32)}
const child = {...first, id:3, text:'Lease', parent_id:1, parent_text:first.text,
    child_count:0, created_at:'2027-03-15T05:55:00.000Z'}
if (files) Object.assign(child,{text:'Lease.png',file_status:'complete'})
const rows=[first,second,child]
window.__TAURI__={
  window:{getCurrentWindow:()=>({onCloseRequested:async()=>{}})},
  core:{invoke:async (cmd,args)=>{
    if(cmd==='notebook_location')return {name:'Test',display:'~/Test',path:'/tmp/Test',contributor:localStorage.writer||''}
    if(cmd==='set_contributor'){
      if(args.name.length>128)throw 'Name too long'
      return localStorage.writer=args.name.trim()
    }
    if(cmd!=='notes')throw Error(cmd)
    const r=args.request
    if(r.op==='add'){
      window.added=r
      return new Promise(resolve=>window.finish=resolve)
    }
    if(r.op==='get')return {...first,children:[child],as_of:54,offset:0}
    window.last=r
    if(!r.by_actor&&!r.by_session&&!r.by_method&&!r.since)
      return {items:r.q?[child]:[first,window.bad?{...second,created_at:'broken'}:second],
              total:r.q?1:2,as_of:54}
    if(r.by_actor==='Enki' && !r.q){
      const extras=Array.from({length:51},(_,i)=>({...first,id:i+4,text:'Visit '+i,session_id:b}))
      return {items:r.offset?[extras[50],child,first]:extras.slice(0,50),total:53,as_of:54}
    }
    const items=rows.filter(n=>(!r.by_actor||n.actor===r.by_actor)&&(!r.by_session||n.session_id===r.by_session)&&
      (!r.by_method||n.method===r.by_method)&&(!r.since||n.created_at>=r.since&&n.created_at<r.before)&&
      (!r.q||n.text.includes(r.q)))
    return {items,total:items.length,as_of:54}
  }}
}
"""
with sync_playwright() as p:
    browser = p.chromium.launch(executable_path=os.getenv('CHROMIUM'))
    page = browser.new_page(locale='en-US', timezone_id='America/Denver')
    page.set_default_timeout(7000)
    errors = []
    page.on('pageerror', lambda e: errors.append(str(e)))
    page.add_init_script("const files=" + ("true" if (ui.parent/'files.js').exists() else "false") + ";\n" + bridge)
    page.goto(ui.as_uri())
    loc = page.locator
    toggle = loc('#showProvenance')
    expect(toggle).not_to_be_checked()
    expect(loc('.row time')).to_have_count(2)
    expect(loc('.facet')).to_have_count(0)
    expect(loc('.row small').first).not_to_contain_text('Enki')
    loc('#write').fill('Home draft')
    loc('[data-id="1"]').click()
    expect(loc('#current time')).to_contain_text('12:05 AM')
    expect(loc('.row time')).to_contain_text('11:55 PM')
    if page.title().endswith('Files'):
        expect(loc('.row small')).to_contain_text('File')
        expect(loc('.fileExport')).to_be_visible()
    loc('#write').fill('Child draft')
    toggle.check()
    expect(loc('#current .method')).to_have_text('MCP')
    expect(loc('.row .actor')).to_have_text('Enki')
    session = '0123456789' + 'a'*22
    assert session in loc('.row .session').get_attribute('title')
    loc('.row .session').click()
    assert page.evaluate('last.by_session') == session
    expect(loc('#filter')).to_contain_text(session)
    expect(loc('#capture')).to_be_hidden()
    expect(loc('.row')).to_have_count(2)
    loc('.row .day').first.click()
    # The local day of the spring clock change is only 23 hours long.
    assert page.evaluate('[last.since,last.before]') == [
        '2027-03-14T07:00:00.000Z','2027-03-15T06:00:00.000Z']
    loc('.row .method').first.click()
    assert page.evaluate('last.by_method') == 'MCP'
    loc('.row .actor').first.click()
    expect(loc('#count')).to_have_text('1–50 of 53')
    loc('#next').click()
    expect(loc('#count')).to_have_text('51–53 of 53')
    loc('[data-id="3"] .openEntry').click()
    expect(loc('.hit')).to_contain_text('Lease')
    expect(loc('#write')).to_have_value('Child draft')
    page.keyboard.press('Escape')
    expect(loc('#count')).to_have_text('51–53 of 53')
    assert page.evaluate('[last.by_actor,last.offset,last.as_of]') == ['Enki',50,54]
    loc('#search').fill('Lease')
    expect(loc('#count')).to_have_text('1 result')
    assert page.evaluate('[last.by_actor,last.q]') == ['Enki','Lease']
    toggle.uncheck()
    expect(loc('.row time')).to_be_visible()
    expect(loc('.facet')).to_have_count(0)
    loc('#clearFilter').click()
    expect(loc('#filter')).to_be_hidden()
    expect(loc('#search')).to_have_value('Lease')
    page.keyboard.press('Escape')
    expect(loc('#write')).to_have_value('Home draft')
    toggle.check()
    second = loc('[data-id="2"]')
    expect(second.locator('.actor')).to_have_text('Unknown')
    expect(second.locator('.method')).to_have_text('Desktop')
    expect(second.locator('.session')).to_have_text('Session ' + 'd'*10)
    page.evaluate('window.bad=true')
    page.keyboard.press('Control+r')
    expect(second).to_contain_text('Date unavailable')
    expect(second.locator('.day')).to_have_count(0)
    expect(loc('[data-id="1"] time')).to_be_visible()
    page.evaluate('window.bad=false')
    page.keyboard.press('Control+r')
    expect(second.locator('.day')).to_have_count(1)
    loc('#contributor').click()
    loc('#name').fill('A'*129)
    loc('#saveName').click()
    expect(loc('#nameError')).to_be_visible()
    loc('#name').fill('  Jo <Smith>  ')
    loc('#name').press('Enter')
    expect(loc('#contributor')).to_have_text('Jo <Smith>')
    expect(loc('#write')).to_have_value('Home draft')
    loc('#write').press('Enter')
    loc('#contributor').click()
    loc('#name').fill('New writer')
    loc('#saveName').click()
    expect(loc('#nameError')).to_contain_text('pending')
    page.evaluate('finish()')
    page.evaluate('window.drainNotes()')
    assert set(page.evaluate('added')) <= {'op','text','parent_id'}
    loc('#cancelName').click()
    page.reload()
    expect(loc('#contributor')).to_have_text('Jo <Smith>')
    expect(toggle).not_to_be_checked()
    loc('#contributor').click()
    loc('#name').fill('')
    loc('#saveName').click()
    expect(loc('#contributor')).to_have_text('Set name')
    page.set_viewport_size(dict(width=350,height=540))
    toggle.check()
    loc('.row .session').first.click()
    assert page.evaluate('document.documentElement.scrollWidth <= innerWidth')
    expect(loc('#clearFilter')).to_be_in_viewport()
    assert not errors, errors
    browser.close()
    print('PASS  Provenance, local dates, missing date recovery, filters, pagination, drafts and writer changes')
