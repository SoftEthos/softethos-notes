interface Window {
  __TAURI__: {window?:{getCurrentWindow:()=>{title:()=>Promise<string>}},core:{invoke:<T>(command:string,args:object)=>Promise<T>}}
  // The native shell owns the notebook location. The UI can only display it.
  hasPendingNotes:()=>boolean
  drainNotes:()=>Promise<void>
}
(() => {
type Note={id:number,text:string,actor:string,created_at:string,method:'Desktop'|'CLI'|'MCP',session_id:string,parent_id:number|null,parent_text:string|null,child_count:number}
type Page={items:Note[],total:number,as_of:number}
type Detail=Note & {children:Note[],offset:number,as_of:number}
type Draft={parent:number,text:string,error?:string}
const rpc=<T>(request:object)=>window.__TAURI__.core.invoke<T>('notes',{request})
const $=<T extends HTMLElement=HTMLElement>(sel:string)=>document.querySelector<T>(sel)!
function make<K extends keyof HTMLElementTagNameMap>(tag:K,cls='',text=''){
  const node=document.createElement(tag)
  node.className=cls;node.textContent=text
  return node
}
const newBook=$<HTMLButtonElement>('#newBook'), openBook=$<HTMLButtonElement>('#openBook')
const bookError=$('#bookError')
const locationBox=$('#locationBox'),locationButton=$<HTMLButtonElement>('#location')
const locationPanel=$('#locationPanel'),locationStatus=$('#locationStatus')
const show=$<HTMLButtonElement>('#showInFiles'),copy=$<HTMLButtonElement>('#copyPath')
const invoke=window.__TAURI__.core.invoke
const contributor=$<HTMLButtonElement>('#contributor'), nameDialog=$<HTMLDialogElement>('#nameDialog')
const nameField=$<HTMLInputElement>('#name'), nameError=$('#nameError')
const saveName=$<HTMLButtonElement>('#saveName'), cancelName=$<HTMLButtonElement>('#cancelName')
let writer=''
function showName(value:string){
  writer=value
  $('#contributor bdi').textContent=value||'Set name'
  contributor.title=value?'Writing as '+value+' · Change name':'Set your name for new entries'
  contributor.disabled=false
}
contributor.onclick=()=>{
  nameField.value=writer
  nameError.hidden=true
  nameDialog.showModal()
  nameField.select()
}
cancelName.onclick=()=>nameDialog.close()
nameDialog.oncancel=e=>{if(saveName.disabled)e.preventDefault()}
$('#nameDialog form').onsubmit=async e=>{
  e.preventDefault()
  if(saveName.disabled)return
  // Keep the current writer until all their submissions have finished.
  // The modal prevents another submission while the native session changes.
  if(window.hasPendingNotes()){
    nameError.textContent='Finish or review pending saves before changing your name.'
    nameError.hidden=false
    return
  }
  saveName.disabled=cancelName.disabled=nameField.disabled=true
  try{
    showName(await invoke<string>('set_contributor',{name:nameField.value}))
    nameDialog.close()
  }catch(reason){
    nameError.textContent=String(reason)
    nameError.hidden=false
  }finally{
    saveName.disabled=cancelName.disabled=nameField.disabled=false
    if(nameDialog.open)nameField.focus()
  }
}
type LocationInfo={name:string,display:string,path:string,contributor:string}
if(window.__TAURI__.window)void invoke<LocationInfo>('notebook_location',{}).then(info=>{
  $('#home span').textContent=info.name
  $('#home').title=info.name+' · Home (Ctrl+N)'
  document.title=info.name+' — '+document.title
  $('#location bdi').textContent=info.display
  $('#fullPath').textContent=info.path
  locationButton.title=info.path
  showName(info.contributor||'')
  locationBox.hidden=false
}).catch(reason=>{
  $('#bookError span').textContent=String(reason)
  bookError.hidden=false
})
function toggleLocation(open:boolean){
  locationButton.setAttribute('aria-expanded',String(open))
  locationPanel.hidden=!open
  locationStatus.hidden=true
  if(open)show.focus()
}
locationButton.onclick=()=>toggleLocation(locationPanel.hidden)
for(const event of ['click','focusin'])document.addEventListener(event,e=>{
  if(!locationPanel.hidden&&!locationBox.contains(e.target as Node))toggleLocation(false)
})
async function locationAction(reveal:boolean){
  if(show.disabled)return
  show.disabled=copy.disabled=true
  locationStatus.hidden=true
  try{
    await invoke(reveal?'show_in_files':'copy_file_path',{})
    if(reveal){toggleLocation(false);locationButton.focus()}
    else{
      locationStatus.textContent='File path copied'
      locationStatus.classList.remove('failed')
      locationStatus.hidden=false
    }
  }catch(error){
    locationStatus.textContent=String(error)
    locationStatus.classList.add('failed')
    locationStatus.hidden=false
  }finally{
    show.disabled=copy.disabled=false
    if(!locationPanel.hidden)(reveal?show:copy).focus()
  }
}
show.onclick=()=>void locationAction(true)
copy.onclick=()=>void locationAction(false)
async function chooseBook(create:boolean){
  if(newBook.disabled)return
  newBook.disabled=openBook.disabled=true
  bookError.hidden=true
  try{
    await window.__TAURI__.core.invoke('choose_notebook',{create})
  }catch(error){
    $('#bookError span').textContent=String(error)
    bookError.hidden=false
  }finally{
    newBook.disabled=openBook.disabled=false
  }
}
newBook.onclick=()=>void chooseBook(true)
openBook.onclick=()=>void chooseBook(false)
$('#bookError button').onclick=()=>{bookError.hidden=true;openBook.focus()}
const write=$<HTMLTextAreaElement>('#write'), save=$<HTMLButtonElement>('#saveNote')
const search=$<HTMLInputElement>('#search'), feed=$('#feed'), current=$('#current'), capture=$('#capture')
const prev=$('#prev'),next=$('#next'),back=$('#back'),status=$('#status')
const drafts=new Map<number,string>(), limit=50
let parent=0, offset=0, target=0, generation=0, timer=0, unavailable=false
let asOf:number|undefined
type Criteria={by_actor?:string,by_session?:string,by_method?:string,since?:string,before?:string}
type Filter={label:string,criteria:Criteria}
let filter:Filter|undefined
let home:{query:string,offset:number,top:number,asOf?:number,filter?:Filter}={query:'',offset:0,top:0}
const provenance=$<HTMLInputElement>('#showProvenance')
const filterBox=$('#filter')
$('#clearFilter').onclick=()=>navigate(0,search.value)
const entries=(n:number)=>n+(n===1?' entry':' entries')
const numberOf=(n:number,word:string)=>n+' '+word+(n===1?'':'s')
const dates=new Intl.DateTimeFormat(undefined,{month:'short',day:'numeric',year:'numeric',hour:'numeric',minute:'2-digit'})
const days=new Intl.DateTimeFormat(undefined,{month:'short',day:'numeric',year:'numeric'})
function stamp(meta:HTMLElement,n:Note){
  const when=new Date(n.created_at)
  // A damaged or missing date should not prevent reading the other entries.
  const valid=typeof n.created_at==='string'&&Number.isFinite(when.getTime())
  const time=valid?make('time','',dates.format(when)):make('span','','Date unavailable')
  if(time instanceof HTMLTimeElement)time.dateTime=n.created_at
  meta.title='#'+n.id+' · '+n.created_at
  const detail=!parent&&n.child_count?entries(n.child_count)+' · ':''
  meta.replaceChildren(detail)
  if(!provenance.checked){meta.append(time);return}

  // The label may be abbreviated, but filtering always uses the complete value.
  function facet(kind:string,content:string|HTMLElement,label:string,criteria:Criteria){
    const button=make('button','facet '+kind)
    button.append(content)
    button.title='Filter by '+label
    button.setAttribute('aria-label',button.title)
    button.onclick=()=>navigate(0,'',0,0,0,undefined,{label,criteria})
    return button
  }
  // Local calendar days can be shorter or longer than 24 hours.
  const start=new Date(when),end=new Date(when)
  start.setHours(0,0,0,0)
  end.setDate(end.getDate()+1);end.setHours(0,0,0,0)
  if(valid&&Number.isFinite(start.getTime())&&Number.isFinite(end.getTime())){
    const day=facet('day',time,days.format(when),{since:start.toISOString(),before:end.toISOString()})
    day.title+=' · '+meta.title
    meta.append(day)
  }else meta.append(time)
  meta.append(' · ',facet('method',n.method,'Method · '+n.method,{by_method:n.method}))
  meta.append(' · ',facet('actor',make('bdi','',n.actor),'Contributor · '+n.actor,{by_actor:n.actor}))
  meta.append(' · ',facet('session','Session '+n.session_id.slice(0,10),
    'Session · '+n.session_id,{by_session:n.session_id}))
}
function resize(){
  save.disabled=!write.value.trim()
  write.style.height='auto';write.style.height=write.scrollHeight+'px'
}
function heading(text:string){
  const title=$('#current h1')
  title.textContent=text
  title.classList.toggle('long',text.length>90)
}
function open(n:Note){
  home={query:search.value,offset,top:feed.scrollTop,asOf,filter}
  heading(n.parent_text??n.text);$('#current small').textContent='';current.scrollTop=0
  navigate(n.parent_id??n.id,'',0,n.parent_id?n.id:0)
}
function navigate(id=0,query='',start=0,hit=0,top=0,resume?:number,selected?:Filter){
  clearTimeout(timer)
  if(write.value)drafts.set(parent,write.value);else drafts.delete(parent)
  parent=id;offset=start;target=hit;search.value=query;asOf=resume
  write.value=drafts.get(parent)||''
  current.hidden=!parent
  if(!parent){heading('');$('#current small').replaceChildren()}
  filter=selected
  filterBox.hidden=!filter
  $('#filter span').textContent=filterBox.title=filter?.label||''
  back.hidden=!parent&&!query.trim()&&!filter
  $('#back span').textContent=parent&&(home.query.trim()||home.filter)?'Search results':'Notes'
  write.placeholder=parent?'Add an entry…':'Write a note…'
  write.setAttribute('aria-label',parent?'Add an entry':'New note')
  capture.hidden=!!query.trim()||!!filter||unavailable
  displayed=undefined;feed.replaceChildren();$('#toolbar').hidden=true
  resize()
  if(!capture.hidden)write.focus()
  else if(query||filter)search.focus()
  void refresh(top)
}
function goBack(){
  if(parent)navigate(0,home.query,home.offset,0,home.top,home.asOf,home.filter)
  else navigate()
}
function row(n:Note,query:string){
  // Filter buttons must be siblings of the note's open button.
  const node=parent?make('article','row'):provenance.checked?make('div','row browse'):make('button','row browse')
  node.dataset.id=String(n.id)
  const body=make('span','body')
  body.dir='auto'
  if(n.parent_text!==null&&!parent)body.append(make('span','parent',n.parent_text))
  const match=parent&&n.id===target?home.query.trim():query
  const i=match?n.text.toLowerCase().indexOf(match.toLowerCase()):-1
  if(i<0)body.append(n.text)
  else {
    const prefix=parent?n.text.slice(0,i):(i>12?'…':'')+n.text.slice(Math.max(0,i-12),i).replace(/\s+/g,' ')
    body.append(prefix,make('mark','',n.text.slice(i,i+match.length)),n.text.slice(i+match.length))
  }
  const meta=make('small')
  stamp(meta,n)
  const text=!parent&&provenance.checked?make('button','openEntry'):node
  if(!parent)text.onclick=()=>open(n)
  text.append(body)
  if(text!==node)node.append(text)
  node.append(meta)
  if(n.id===target)node.classList.add('hit')
  feed.append(node)
}
// A visibility change only redraws the rows already on screen. It never
// fetches a new page, loses the selected preview or shifts a paging snapshot.
let displayed:Page|Detail|undefined
provenance.onchange=()=>{
  if(!displayed)return
  const before=feed.scrollTop
  draw(displayed,search.value.trim())
  feed.scrollTop=before
}
function draw(data:Page|Detail,q:string){
  if('children' in data){
    heading(data.text)
    stamp($('#current small'),data)
  }
  feed.replaceChildren()
  const list='items' in data?data.items:data.children.slice().reverse()
  for(const n of list)row(n,q)
  if(!list.length&&!parent){
    const empty=make('p','blank')
    empty.append(make('b','',q||filter?'No results':'Start with a name or a thought.'),
      filter?'Try clearing the filter.':q?'Try a different search.':'Press Enter to save. Open a note to write beneath it.')
    feed.append(empty)
  }
}
async function refresh(top?:number){
  const epoch=++generation,q=search.value.trim()
  try{
    const data=parent?await rpc<Detail>({op:'get',id:parent,limit,as_of:asOf,...(target?{around_id:target}:{offset})})
                     :await rpc<Page>({op:'list',q,limit,offset,as_of:asOf,...filter?.criteria})
    if(epoch!==generation)return
    const count='items' in data?data.total:data.child_count
    // Pin multi-page lists so another writer cannot shift the page boundaries.
    asOf=count>limit?data.as_of:undefined
    if('children' in data)offset=data.offset
    if(offset&&offset>=count){offset=0;target=0;void refresh(0);return}
    const before=feed.scrollTop
    displayed=data
    draw(data,q)
    $('#toolbar').hidden=!count
    const first=parent?Math.max(1,count-offset-limit+1):offset+1
    const last=parent?count-offset:Math.min(count,offset+limit)
    $('#count').textContent=count>limit?first+'–'+last+' of '+count:
      parent?entries(count):numberOf(count,q||filter?'result':'note')
    prev.hidden=parent?offset+limit>=count:!offset
    next.hidden=parent?!offset:offset+limit>=count
    prev.textContent=parent?'← Older':'← Previous'
    next.textContent=parent?'Newer →':'Next →'
    $('#error').hidden=true;unavailable=false;capture.hidden=!!q||!!filter;resize()
    if(top!==undefined){
      feed.scrollTop=parent?feed.scrollHeight:top
      const hit=feed.querySelector('.hit')
      ;(hit?.querySelector('mark')||hit)?.scrollIntoView({block:'center'})
    }else feed.scrollTop=before
  }catch(e){
    if(epoch!==generation)return
    $('#error span').textContent=String(e);$('#error').hidden=false
    if(!feed.childElementCount){unavailable=true;capture.hidden=true}
  }
}
function page(direction:number){
  prev.hidden=next.hidden=true
  target=0;offset+=limit*direction*(parent?-1:1)
  void refresh(0)
}
prev.onclick=()=>page(-1)
next.onclick=()=>page(1)
$('#error button').onclick=()=>void refresh(0)
$('#home').onclick=()=>navigate()
back.onclick=goBack
search.oninput=()=>{
  clearTimeout(timer);++generation
  const q=search.value
  if(parent){if(write.value)drafts.set(parent,write.value);else drafts.delete(parent)
    parent=0;write.value=drafts.get(0)||'';current.hidden=true;heading('');$('#current small').replaceChildren()}
  target=offset=0;asOf=undefined;back.hidden=!q.trim()&&!filter;$('#back span').textContent='Notes'
  capture.hidden=!!q.trim()||!!filter||unavailable
  displayed=undefined;feed.replaceChildren();$('#toolbar').hidden=true
  timer=window.setTimeout(()=>void refresh(0),q.trim()?100:0)
}

// Enter snapshots both text and parent. Failed writes stay separate from
// whatever the user typed afterwards, even across navigation.
const failed:Draft[]=[]
const dialog=$<HTMLDialogElement>('dialog'),draft=$<HTMLTextAreaElement>('#draft')
const retry=$<HTMLButtonElement>('#retry')
let queued=0, slow=0, writes=Promise.resolve()
window.hasPendingNotes=()=>!!(queued||failed.length)
window.drainNotes=async()=>{while(queued)await writes}
function showStatus(){
  status.hidden=!failed.length&&!queued
  status.classList.toggle('failed',!!failed.length)
  $('#review').hidden=!failed.length
  $('#status span').textContent=failed.length?numberOf(failed.length,'unsaved note'):'Saving…'
}
function submit(item:Draft){
  if(++queued===1)slow=window.setTimeout(showStatus,250)
  writes=writes.then(async()=>{
    try{
      await rpc<Note>({op:'add',text:item.text,parent_id:item.parent||undefined})
      if(parent===item.parent){++generation;offset=target=0;asOf=undefined}
    }catch(e){
      item.error=String(e);failed.push(item)
    }finally{
      if(!--queued){
        clearTimeout(slow)
        void refresh(parent===item.parent?0:undefined)
      }
      if(failed.length||!queued)showStatus()
    }
  })
}
function enter(){
  if(!write.value.trim()||capture.hidden)return
  submit({parent,text:write.value})
  write.value='';drafts.delete(parent);resize();write.focus()
}
write.oninput=resize
write.onkeydown=e=>{
  if(e.key!=='Enter'||e.shiftKey||e.isComposing||e.keyCode===229)return
  e.preventDefault();if(!e.repeat)enter()
}
capture.onsubmit=e=>{e.preventDefault();enter()}
$('#review').onclick=()=>{
  const note=failed[0]
  $('#title').textContent=note.parent?'Unsaved entry under #'+note.parent:'Unsaved note'
  $('dialog p').textContent=note.error||''
  draft.value=note.text;retry.disabled=!draft.value.trim()
  dialog.showModal();draft.focus()
}
draft.oninput=()=>{failed[0].text=draft.value;retry.disabled=!draft.value.trim()}
retry.onclick=()=>{dialog.close();submit(failed.shift()!);showStatus()}
$('#discard').onclick=()=>{dialog.close();failed.shift();showStatus()}
document.addEventListener('keydown',e=>{
  if(document.querySelector('dialog[open]')||e.isComposing)return
  if(!locationPanel.hidden&&e.key==='Escape'){
    e.preventDefault();toggleLocation(false);locationButton.focus();return
  }
  if(e.ctrlKey||e.metaKey){
    switch(e.key.toLowerCase()){
      case 'k':e.preventDefault();search.focus();search.select();break
      case 'n':
        e.preventDefault()
        if(!e.shiftKey)navigate()
        else if(!e.repeat)void chooseBook(true)
        break
      case 'o':e.preventDefault();if(!e.repeat)void chooseBook(false);break
      case 'r':e.preventDefault();asOf=undefined;void refresh();break
    }
  }else if(e.key==='Escape'){
    e.preventDefault()
    if(parent||search.value||filter)goBack();else write.focus()
  }
})
window.onfocus=()=>{if(!document.querySelector('dialog[open]')&&asOf===undefined)void refresh()}
window.onresize=resize
navigate()
})()
