// The settings page. Settings are described as data, so one search finds all of them.
// Those for this device work; the rest show the idea and forget what you change when the page reloads.
export const tried={},SCANNED=[['auto','Add details'],['ask','Ask me first'],['no','Only list them']]
export function settingsPage({el,icon,num,get,main,local,sfw,setSfw}){
  const pick=(k,opts,first)=>({kind:'pick',k,opts,first}),flip=(k,first)=>({kind:'flip',k,first}),act=(text,danger)=>({kind:'act',text,danger}),val=text=>({kind:'val',text}),field=(k,first,unit)=>({kind:'field',k,first,unit}),lines=(items,add)=>({kind:'lines',items,add})
  const S=f=>({scenes:'…',bytes:'…',...f})
  const build=n=>[
    {id:'look',part:'This device',name:'Look and playback',real:true,rows:[
      ['Colours','Same as device follows its light and dark setting.',{...pick('mode',[['dark','Dark'],['light','Light'],['auto','Same as device']],'dark'),live:true}],
      ['Open on','The page Alcova starts with.',{...pick('start',[['scenes','Scenes'],['performers','Performers'],['moments','Moments']],'scenes'),live:true}],
      ['Play moments by themselves','Those in view play silently. Turned off, they play under the mouse.',{...flip('clips',true),live:true}]]},
    {id:'sfw',part:'This device',name:'SFW mode',real:true,rows:[
      ['SFW mode','Also the eye at the top, in the menu and on the player, or Alt+S. It covers pictures and videos and turns the sound off.',{kind:'sfw'}],
      ['Turn on when Alcova opens','Every new tab starts covered.',{...flip('sfwStart',false),live:true}],
      ['Pictures','Blurred ones keep a hint of shape, without colour.',{...pick('sfwPics',[['blur','Blurred'],['hide','Hidden']],'blur'),live:true}],
      ['Cover names and tags too','Titles and tags often say as much as the pictures.',{...flip('sfwWords',true),live:true}],
      ['Show what the mouse is on','Off is safer when someone may walk by.',{...flip('sfwPeek',false),live:true}]]},
    {id:'account',part:'You',name:'Account and keys',rows:[
      ['Name','',field('name','You')],['Password','Only needed once sign-in is on.',act('Set a password')],
      ['Signed-in devices','Sign out any you no longer use.',lines([['This browser','Active now'],['Living room TV','Example, 2 days ago','Sign out']])],
      ['API keys','For your own scripts. A key is shown once and never allows more than you may do.',lines([['Example script','Read only, used yesterday','Remove']],'New key')]]},
    {id:'libraries',part:'Server',name:'Libraries',rows:[
      ['Libraries','Sets of folders, seen by everyone or only by the people you choose.',lines([['Main library',`${n.scenes} scenes, ${n.bytes}, everyone`,'Edit']],'Add library')],
      ['Add new files as they appear','Alcova watches the folders.',flip('watch',true)],
      ['When a scan finds new files','Details are only added by themselves when the match is certain: the same file and length, or similar pictures and the same length, with no other scene matching as well.',pick('scanned',SCANNED,'auto')],
      ['If the file isn’t known, use its name','Sure means that the studio, the date, a performer or the title, and the length all agree with one scene only. Anything less is a suggestion.',pick('names',[['add','Add when sure'],['suggest','Only suggest'],['no','Don’t']],'add')],
      ['Check all folders','Finds changes that watching missed, such as on network drives.',pick('scan',[['hour','Hourly'],['night','Nightly'],['no','Never']],'night')],
      ['Scan now','Looks through all folders for new, changed and missing files.',act('Scan now')],
      ['Skip files named','Separate with commas.',field('skip','*.part, sample*')],
      ['When a file disappears','Scenes keep their details, in case the file comes back.',pick('gone',[['keep','Keep and mark'],['ask','Ask after 30 days']],'keep')]]},
    {id:'metadata',part:'Server',name:'Metadata',rows:[
      ['Databases','The first with a certain match fills in the details. The others only add their link.',lines([['StashDB','Key saved','Replace key'],['ThePornDB','No key yet','Add key']],'Add database')],
      ['Scrapers','Made by clicking in the companion extension.',lines([['Example site','Works, checked yesterday','Edit']],'Add scraper')],
      ['New performers on a scene','Added together with the scene. Somebody known by a first name only always waits for you.',pick('people',[['full','Add with details'],['name','Name only'],['no','Ask me']],'full')],
      ['Add men too','Otherwise they are left off the scene. You can always add them yourself.',flip('men',false)],
      ['Tags Alcova doesn’t know','',pick('unknown',[['list','List for review'],['make','Create'],['drop','Ignore']],'list')],
      ['Tall from','Used for the height groups.',field('tall','170','cm')]]},
    {id:'work',part:'Server',name:'Background work',rows:[
      ['Previews of scenes','Played under the mouse.',flip('previews',true)],
      ['Previews of moments','About 150 KB each. Without this they are made when first seen.',flip('moments',true)],
      ['Pictures for the timeline','',flip('sprites',true)],
      ['Use the computer','Playing a video always comes first.',pick('power',[['low','Gently'],['mid','Normally'],['all','Fully']],'mid')],
      ['Heavy work','',pick('when',[['any','Any time'],['night','Only at night']],'any')]]},
    {id:'people',part:'Server',name:'People',rows:[
      ['Ask people to sign in','Can be off while you are the only one. Anyone on your network can then open Alcova.',flip('signin',false)],
      ['People','Each has their own ratings, favourites and history.',lines([['You','Administrator']],'Add person')],
      ['Members may edit','Titles, tags and performers are shared by everyone.',flip('edit',true)]]},
    {id:'plugins',part:'Server',name:'Plugins',rows:[
      ['Installed','A plugin only gets the access you allow.',lines([['Handy badges','Example, reads scenes','Settings']],'Add plugin')],
      ['Covers are chosen by','Installing a plugin never changes this.',pick('covers',[['own','Alcova'],['plugin','Example plugin']],'own')]]},
    {id:'stash',part:'Server',name:'Move from Stash',rows:[
      ['Stash database','Only read, never changed. A full copy is kept.',field('db','/path/to/stash-go.sqlite')],
      ['What comes along','Scenes, performers, studios, tags, markers, covers, ratings, play history and StashDB links.',val('Everything')],
      ['Reuse previews from Stash','Saves making them again.',flip('reuse',true)],
      ['Start','Shows what it found first, and asks before moving anything.',act('Look at the database')]]},
    {id:'storage',part:'Server',name:'Storage and backups',rows:[
      ['Back up every night','The database, without keys for other services.',flip('backup',true)],
      ['Keep','',pick('keep',[['7','7 days'],['30','30 days']],'7')],
      ['Back up now','',act('Back up')],
      ['Remove previews nobody has watched','Frees space. They are made again when needed.',act('Choose what to remove',true)]]}]
  const row=(r,s)=>{const[name,help,c]=r,value=()=>c.live?local.get(c.k,c.first):tried[c.k]??c.first,set=v=>{if(c.live)local.set(c.k,v);else tried[c.k]=v;again()}
    const label={'aria-label':name,'data-key':s.id+name}
    const ctl=c.kind==='flip'||c.kind==='sfw'?(()=>{const on=c.kind==='sfw'?sfw():value();return el('button',{...label,class:'flip',role:'switch','aria-checked':String(on),onclick:()=>{if(c.kind==='sfw'){setSfw(!on);again()}else set(!on)}},el('i'))})()
      :c.kind==='pick'?el('div',{class:'seg',role:'group','aria-label':name},c.opts.map(([v,t])=>el('button',{'data-key':s.id+name+v,'aria-pressed':String(value()===v),onclick:()=>set(v)},t)))
      :c.kind==='field'?el('label',{class:'fld'},(()=>{const i=el('input',{...label,onchange:e=>set(e.target.value)});i.value=value();return i})(),c.unit)
      :c.kind==='val'?el('span',{class:'val'},c.text)
      :c.kind==='act'?el('button',{...label,class:'do'+(c.danger?' danger':''),'aria-label':c.text,onclick:todo},c.text)
      :el('div',{class:'lines'},c.items.map(([a,b,x])=>el('div',{},el('span',{},el('b',{},a),el('small',{},b)),x&&el('button',{class:'do',onclick:todo},x))),c.add&&el('button',{class:'do add',onclick:todo},c.add))
    return el('div',{class:'set1'+(c.kind==='lines'||c.kind==='field'&&!c.unit||c.kind==='pick'&&c.opts.length>2?' tall':'')},el('div',{},el('h3',{},name),help&&el('p',{},help)),ctl)}
  const todo=e=>{const b=e.currentTarget,t=b.dataset.t||=b.textContent;b.textContent='Not in this mockup';clearTimeout(b.t);b.t=setTimeout(()=>b.textContent=t,1600)}
  let shown={id:'',q:''},facts=S({}),again=()=>draw(shown.id,shown.q)
  function draw(id,q=''){
    shown={id,q};const all=build(facts),words=q.toLowerCase().split(/\s+/).filter(Boolean),a=document.activeElement,key=main.contains(a)&&a.dataset.key
    const here=all.find(s=>s.id===id)||all[0],note=s=>!s.real&&el('p',{class:'mock'},'Shown as an idea: changes here do nothing yet.')
    const parts=[...new Set(all.map(s=>s.part))],nav=el('nav',{class:'snav','aria-label':'Settings'},parts.map(p=>el('div',{},el('h4',{},p),all.filter(s=>s.part===p).map(s=>el('a',{href:'#/settings/'+s.id,'aria-current':!q&&s===here?'page':null},s.name)))))
    const hits=words.length?all.map(s=>({...s,rows:s.rows.filter(r=>{const t=[s.name,r[0],r[1],...(r[2].opts||[]).map(o=>o[1]),...(r[2].items||[]).map(i=>i[0])].join(' ').toLowerCase();return words.every(w=>t.includes(w))})})).filter(s=>s.rows.length):[here]
    const body=el('div',{class:'sbody'},hits.length?hits.map(s=>el('section',{},el('h2',{},s.name),note(s),el('div',{class:'sets'},s.rows.map(r=>row(r,s))))):el('p',{class:'end'},'No setting matches.'))
    main.dataset.frame='settings';main.replaceChildren(el('div',{class:'settings'+(id||q?' in':'')},el('div',{class:'head'},(id&&!q)&&el('a',{class:'sback',href:'#/settings','aria-label':'All settings'},icon('back')),el('h1',{},'Settings')),nav,body))
    if(key)[...main.querySelectorAll('[data-key]')].find(e=>e.dataset.key===key)?.focus({preventScroll:true})
  }
  get('/api/v1/stats').then(s=>{facts={scenes:num(s.scenes),bytes:(s.bytes/1e12).toFixed(1)+' TB'};if(main.dataset.frame==='settings'&&!main.contains(document.activeElement))again()}).catch(()=>{})
  return draw
}
