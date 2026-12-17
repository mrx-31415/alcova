// One editor for scenes and performers. A lookup fills what is empty, and offers the rest to choose.
// In this mockup nothing is looked up anywhere and nothing is saved; the examples come from the library itself.
import {tried,SCANNED} from '/settings.js'
export function metadata({el,icon,num,get,main,time,day,img,photo,country,opened,refresh}){
  const dlg=el('dialog',{id:'edit'}),note=el('div',{id:'note',role:'status'});document.body.append(dlg,note);let gone=0,before=null
  const say=t=>{(dlg.open?dlg:document.body).append(note);note.textContent=t;note.classList.add('on');clearTimeout(gone);gone=setTimeout(()=>note.classList.remove('on'),3200)}
  const open=()=>{up=null;if(!dlg.open){before=location.hash;history.pushState(null,'');dlg.showModal();document.querySelector('.player video')?.pause()}}
  let up=null;const close=()=>{if(up)return up(null);if(dlg.open){dlg.close();history.back()}}
  dlg.oncancel=e=>{e.preventDefault();close()};addEventListener('popstate',()=>{up=null;if(dlg.open)dlg.close()})
  const pic=c=>el('span',{class:'pic'},img('/d/cover/'+c,'200px')),who=p=>photo({name:p.name,pic:p.pic},'90px')
  const F={scene:[['title','Title','text'],['studio','Studio','one'],['date','Released','date'],['performers','Performers','many'],['tags','Tags','many'],['details','About','long'],['code','Code','text'],['urls','Links','links']],
    performer:[['name','Name','text'],['aliases','Other names','words'],['birthdate','Born','date'],['country','Country','text'],['height','Height, cm','text'],['measurements','Measurements','text'],['type','Breasts are','pick',['Natural','Fake']],['hair_color','Hair','text'],['eye_color','Eyes','text'],['tattoos','Tattoos','text'],['piercings','Piercings','text'],['details','About','long'],['urls','Links','links']],
    bulk:[['studio','Set studio','one'],['performers','Add performers','many'],['tags','Add tags','many'],['less','Remove tags','many']],people:[['tags','Add tags','many'],['less','Remove tags','many']]}
  // What is known about somebody, in one line.
  const facts=d=>[d.birthdate&&'Born '+day(d.birthdate),d.country&&country(d.country),d.height&&d.height+' cm',d.measurements,d.type].filter(Boolean).join(' · ')
  const none=v=>v==null||v===''||Array.isArray(v)&&!v.length,id=x=>x?.id??x,list=t=>t==='many'||t==='links'||t==='words',same=(a,b)=>JSON.stringify(a?.name??a)===JSON.stringify(b?.name??b),show=(k,v)=>k==='birthdate'||k==='date'?day(v):v?.name??String(v)
  const head=(t,k)=>el('div',{class:'ehead'},el('h2',{},t),el('button',{class:'ex','aria-label':'Close',onclick:close},icon('close')))
  /** What a candidate looks like, with why it was found. */
  const cand=(c,kind,use,text)=>{const f=c.fields;return el('div',{class:'cand is-'+kind},kind==='scene'?pic(f.cover):who({name:f.name,pic:f.photo}),el('div',{},el('b',{},f.title||f.name||'Untitled'),el('small',{},(kind==='scene'?[f.studio?.name,day(f.date),f.performers.slice(0,3).map(p=>p.name).join(', ')]:[day(f.birthdate),f.country&&country(f.country)]).filter(Boolean).join(' · ')),el('small',{class:c.sure?'why sure':'why'},c.sure&&icon('check'),`${c.source}: ${c.why}`),f.performers?.some(p=>p.fresh)&&el('small',{class:'adds'},'Adds ',f.performers.filter(p=>p.fresh).map(p=>p.name).join(' and '),', with details')),el('button',{class:'do',onclick:e=>use(c,e)},text))}
  async function editor(kind,item,o={}){
    if(!o.back)open();dlg.replaceChildren(head('…'));const d=o.draft||await get(`/d/draft/${kind}/${item}${o.find?'?gaps=1':o.fresh?'?fresh=1':''}`).catch(()=>null);if(!dlg.open)return;if(!d)return dlg.replaceChildren(head('Couldn’t open this'))
    const many=kind==='bulk'||kind==='people',v=structuredClone(d.now),added={},took={};let offer=null,looking=false
    const take=c=>{offer=c;let n=0;for(const[k,,t]of F[kind]){const x=c.fields[k];if(none(x))continue
        if(list(t)){const has=new Set((v[k]||[]).map(id)),more=x.filter(y=>!has.has(id(y)));if(more.length){v[k]=[...v[k]||[],...more];added[k]=new Set(more.map(id));n++}}else if(none(v[k])){v[k]=x;took[k]=c.source;n++}}
      const p=kind==='scene'?'cover':'photo';if(!v[p]&&c.fields[p]){v[p]=c.fields[p];took[p]=c.source;n++}say(n?`Filled in ${n} ${n===1?'field':'fields'}. Check them, then save.`:'Nothing to add: everything already matches.')}
    const savetext=()=>{const n=kind==='scene'?(v.performers||[]).filter(p=>p.fresh).length:0;return n?`Save and add ${n===1?'performer':n+' performers'}`:'Save'}
    const draw=()=>{
      const y=dlg.querySelector('.ebody')?.scrollTop||0,field=([k,name,t,opts])=>{
        const x=v[k],src=took[k],other=offer&&!list(t)&&!none(offer.fields[k])&&!same(offer.fields[k],x)?offer.fields[k]:null,set=n=>{v[k]=n;delete took[k]},i={id:'e-'+k,onchange:e=>{set(e.target.value);draw()}}
        const input=t==='long'?(()=>{const a=el('textarea',{...i,rows:4});a.value=x||'';return a})():t==='pick'?el('div',{class:'seg'},[...opts,'Not known'].map(o=>el('button',{type:'button','aria-pressed':String((x||'Not known')===o),onclick:()=>{set(o==='Not known'?null:o);draw()}},o)))
          :t==='text'||t==='date'?(()=>{const a=el('input',{...i,type:'text',placeholder:t==='date'?'YYYY-MM-DD':null,autocomplete:'off'});a.value=x??'';return a})():chipField(k,t,x)
        return el('div',{class:'ef'+(src?' got':'')},el('label',{for:'e-'+k},name,src&&el('small',{},'From '+src)),el('div',{},input,src&&el('button',{class:'undo',onclick:()=>{set(d.now[k]??null);draw()}},'Undo'),other&&el('p',{class:'other'},`${offer.source} says: `,el('b',{},show(k,other)),el('button',{onclick:()=>{v[k]=other;took[k]=offer.source;draw()}},'Use'))))}
      const chipField=(k,t,x)=>{
        const items=t==='one'?(x?[x]:[]):x||[],kindOf={studio:'studio',performers:'performers',tags:'tags',less:'tags'}[k],box=el('div',{class:'cf'}),sug=el('div',{class:'sug'}),put=n=>{if(t==='one')v[k]=n;else if(!items.some(y=>id(y)===id(n)))v[k]=[...items,n];delete took[k];draw();dlg.querySelector('#e-'+k)?.focus()}
        const inp=el('input',{id:'e-'+k,type:'text',autocomplete:'off',placeholder:t==='one'&&items.length?'Change':t==='links'?'Paste a link':'Add',onkeydown:e=>{if(e.key==='Enter'){e.preventDefault();const q=inp.value.trim();if(q)(sug.querySelector('button')||{click:()=>put(kindOf?{id:'new:'+q,name:q,fresh:true}:q)}).click()}},oninput:async()=>{const q=inp.value.trim();if(!kindOf)return;if(!q)return sug.replaceChildren();const r=(await get('/d/find?q='+encodeURIComponent(q)))[kindOf];if(inp.value.trim()!==q)return;sug.replaceChildren(...r.slice(0,5).map(y=>el('button',{type:'button',onclick:()=>put({id:y.id,name:y.name,pic:y.pic})},y.name,el('i',{},num(y.scenes)))),...r.some(y=>y.name.toLowerCase()===q.toLowerCase())?[]:[el('button',{type:'button',onclick:()=>put({id:'new:'+q,name:q,fresh:true})},`Add “${q}” as new`)])}})
        box.append(...items.map(y=>el('span',{class:'ec'+(added[k]?.has(id(y))?' got':'')},k==='performers'&&who(y),el('span',{},t==='links'?String(y).replace(/^https?:\/\/(www\.)?/,''):y.name??y),y.fresh&&el('em',{title:'Is added to the library with everything found'},'new'),el('button',{type:'button','aria-label':'Remove '+(y.name??y),onclick:()=>{v[k]=t==='one'?null:items.filter(z=>z!==y);draw()}},icon('close')))),inp);return el('div',{},box,sug,k==='performers'&&kind==='scene'&&el('div',{class:'np'},items.filter(y=>y.fresh).map(y=>newPerson(y))))}
      // Somebody the library doesn't have yet: added together with the scene, with everything found about them.
      const newPerson=y=>{
        const swap=n=>{v.performers=v.performers.flatMap(z=>z===y?n?[n]:[]:[z]);draw()},how=y.how||=y.d?'full':'name',set=h=>{y.how=h;draw()}
        const check=async()=>{const at=dlg.querySelector('.ebody').scrollTop,r=y.d?[]:(await get('/d/addable?q='+encodeURIComponent(y.name))).found,back=n=>{up=o.back||null;if(n)Object.assign(y,{name:n.name||y.name,pic:n.photo,d:n,how:'full'});draw();dlg.querySelector('.ebody').scrollTop=at}
          up=back;editor('performer',0,{title:'New performer',save:'Use these details',back,find:!y.d&&'quiet',draft:{now:y.d?structuredClone(y.d):{name:y.name},found:y.d?[{source:'StashDB',why:'linked from this scene',sure:true,fields:y.d}]:r}})}
        const sug=el('div',{class:'sug'}),inp=y.swap&&el('input',{type:'text','aria-label':'Someone in your library',placeholder:'Name of someone in your library',oninput:async()=>{const q=inp.value.trim();if(!q)return sug.replaceChildren();const r=(await get('/d/find?q='+encodeURIComponent(q))).performers;sug.replaceChildren(...r.slice(0,5).map(p=>el('button',{type:'button',onclick:()=>swap({id:p.id,name:p.name,pic:p.pic})},p.name,el('i',{},num(p.scenes)))))}})
        return el('div',{class:'newp1'},el('div',{class:'npt'},who(y),el('div',{},el('b',{},y.name,' ',el('em',{},'new')),el('small',{},y.d?facts(y.d)||'Little is known':'Nothing looked up yet'),y.d&&el('small',{class:'why sure'},icon('check'),'StashDB: linked from this scene'))),
          y.d&&el('div',{class:'seg',role:'group','aria-label':'How to add '+y.name},[['full','Add with details'],['name','Name only']].map(([h,t])=>el('button',{type:'button','aria-pressed':String(how===h),onclick:()=>set(h)},t))),
          el('div',{class:'npb'},el('button',{class:'do',type:'button',onclick:check},y.d?'Check details':'Find details'),el('button',{class:'lnk',type:'button',onclick:()=>{y.swap=!y.swap;draw()}},'Someone I have'),el('button',{class:'lnk',type:'button',onclick:()=>swap(null)},'Leave out')),inp,y.swap&&sug)}
      const p=kind==='scene'?'cover':'photo',q=el('input',{type:'text','aria-label':'Look up',value:o.query??(v.title||v.name||(d.file||'').replace(/\.\w{2,4}$/,'')),placeholder:'Name, title or link',onkeydown:e=>e.key==='Enter'&&look()})
      const look=async()=>{const t=q.value.trim();if(kind==='scene'&&(o.fresh||t!==q.defaultValue)){o.query=t;d.found=await get('/d/search?q='+encodeURIComponent(t));if(!dlg.open)return}looking=true;draw()}
      const found=looking&&el('div',{class:'cands'},d.found.length?d.found.map(c=>cand(c,kind,c=>{take(c);looking=false;draw()},'Use this')):el('p',{class:'mock'},'Nothing found. Try other words, or paste a link to the page.'))
      dlg.replaceChildren(head(o.title||(kind==='scene'?'Edit scene':'Edit performer')),el('div',{class:'ebody'},
        (o.find===true||o.fresh)&&el('p',{class:'mock'},o.find?'Example: some details are left out here to show how they get filled in.':'Example: nothing is really looked up or saved.'),
        many&&el('p',{class:'mock'},o.help),!many&&el('div',{class:'lookup'},q,el('button',{class:'do main',onclick:look},icon('search'),'Find details')),kind==='scene'&&!looking&&el('p',{class:'hint2'},o.fresh?'Change the words if the file name says too little, or paste a link.':'The file itself is checked first, then the words.'),found,
        !many&&el('div',{class:'epic is-'+kind},v[p]?kind==='scene'?pic(v[p]):who({name:v.name||'?',pic:v[p]}):el('span',{class:kind==='scene'?'pic':'photo'}),el('div',{},took[p]&&el('small',{},'From '+took[p]),el('button',{class:'do',onclick:()=>say(kind==='scene'?'In the real version: pick a moment of the video, or a file.':'In the real version: pick from the photos found, or a file.')},kind==='scene'?'Change cover':'Change photo'))),
        ...F[kind].map(field)),el('div',{class:'efoot'},d.file&&el('small',{},d.file),el('button',{class:'do',onclick:close},'Cancel'),el('button',{class:'do main',onclick:()=>{if(o.back)return o.back(v);o.done?.(v);close();setTimeout(()=>say('This is a mockup, so nothing was saved.'),60)}},o.save||savetext())))
      dlg.querySelector('.ebody').scrollTop=looking?0:y}
    if(o.take)take(o.take);else if(o.find)looking=true;draw()
  }
  /** Adding a performer starts with the name, so nobody is added twice. */
  async function addPerformer(){
    open();const out=el('div',{class:'cands'}),q=el('input',{type:'text','aria-label':'Name',placeholder:'Name or link',autocomplete:'off',oninput:()=>{clearTimeout(q.t);q.t=setTimeout(ask,130)}});let n=0
    const ask=async()=>{const me=++n,t=q.value.trim(),r=await get('/d/addable?q='+encodeURIComponent(t));if(me!==n)return
      const blank=()=>editor('performer',0,{title:'Add performer',save:'Add performer',draft:{now:{name:t},found:r.found}})
      out.replaceChildren(...!t?[el('p',{class:'mock'},'In this mockup, only people already in your library can be found. Try: ',...r.tryit.map((x,i)=>[i?', ':'',el('button',{class:'lnk',onclick:()=>{q.value=x;ask()}},x)]).flat())]:[
        r.here.length&&el('h4',{},'Already in your library'),...r.here.slice(0,4).map(p=>el('a',{class:'cand is-performer',href:'#/performer/'+p.id,onclick:e=>{e.preventDefault();dlg.close();location.replace('#/performer/'+p.id)}},who(p),el('div',{},el('b',{},p.name),el('small',{},`${num(p.scenes)} scenes`,p.also&&` · also ${p.also}`)))),
        r.found.length&&el('h4',{},'Found'),...r.found.map(c=>cand(c,'performer',c=>editor('performer',0,{title:'Add performer',save:'Add performer',draft:{now:{},found:r.found},take:c}),'Choose')),
        el('button',{class:'do add',onclick:blank},`Add “${t}” by hand`)].filter(Boolean))}
    dlg.replaceChildren(head('Add performer'),el('div',{class:'ebody'},el('div',{class:'lookup'},q),out));q.focus();ask()
  }
  // New scenes. What a scan may do by itself is one setting, shown here and under Libraries.
  let fresh=null,last=null;const load=async()=>fresh||=await get('/d/new'),scan=()=>tried.scanned??'auto'
  // When the file isn't recognised its name is tried, and a setting says what that may do.
  const named=()=>tried.names??'add',kind=s=>s.by!=='name'||named()==='add'?s.state:named()==='no'?'none':'choice'
  const where=s=>s.settled?'done':scan()==='no'&&!s.looked?'raw':kind(s)==='done'&&scan()!=='auto'?'ready':kind(s)
  const badge=()=>load().then(()=>document.querySelectorAll('.newn').forEach(e=>{const n=fresh.filter(s=>where(s)!=='done').length;e.hidden=!n;if(!e.classList.contains('dot'))e.textContent=n})).catch(()=>{})
  const settle1=(s,c,how='Chosen by you')=>{s.settled=true;s.pick=c;s.how=how},unsettle=s=>{s.settled=false;s.pick=null},again=()=>{newPage();badge()}
  const FIELD={Title:'title',Studio:'studio',Date:'date',Performers:'performers',Tags:'tags',About:'details',Links:'urls'}
  /** Adds the details of many at once: the certain ones, and the first suggestion of the others if asked to. */
  function addMany(list,{first=false,chosenFields=false}={}){
    const before=list.map(s=>[s,s.looked]),done=[];let pickOne=0,nothing=0
    for(const s of list){s.looked=true;if(kind(s)==='none'){nothing++;continue}if(kind(s)==='choice'&&!first){pickOne++;continue}
      const c=structuredClone(s.found[0]),f=c.fields;if(chosenFields){for(const w of off.scene)if(FIELD[w])f[FIELD[w]]=FIELD[w]==='performers'?[]:null;if(plan.people==='no')f.performers=f.performers.filter(p=>!p.fresh)}settle1(s,c,'Added by you');done.push(s)}
    last={text:[`${done.length===1?'1 scene':done.length+' scenes'} filled in`,pickOne&&`${pickOne} to choose`,nothing&&`${nothing} not found`].filter(Boolean).join(', ')+'.',undo:()=>{done.forEach(unsettle);before.forEach(([s,l])=>s.looked=l);last=null;again()},any:done.length>0}
    stop();again();scrollTo({top:0,behavior:'smooth'})}
  const people=list=>[...new Map(list.flatMap(s=>s.found[0]?.fields.performers.filter(p=>p.fresh)||[]).map(p=>[p.id,p.name])).values()]
  async function newPage(){
    await load();if(location.hash.split('/')[1]!=='new')return;main.dataset.frame='new';const settle=(s,c)=>{last=null;settle1(s,c);again()},edit=(s,o)=>editor('scene',s.id,{title:'New scene',fresh:true,done:v=>!s.settled&&settle(s,{source:'You',why:'',fields:{performers:[],cover:s.id,...v}}),...o}),y=scrollY,of=x=>fresh.filter(s=>where(s)===x)
    const file=s=>el('div',{class:'nfile'},pic(s.id),el('div',{},el('b',{class:'fn'},s.file),el('small',{},[time(s.duration),s.height>=2000?'4K':s.height&&s.height+'p'].filter(Boolean).join(' · '))))
    const result=(s,button)=>{const c=s.pick||s.found[0],f=c.fields;return el('div',{class:'nw one done','data-id':s.id},tickbox(s),el('a',{class:'nfile',href:'#/scene/'+s.id},pic(s.id),el('div',{},el('b',{},f.title||s.file),el('small',{},[f.studio?.name,day(f.date)].filter(Boolean).join(' · ')),el('small',{},f.performers.map((p,i)=>[i?', ':'',p.name,p.fresh&&el('em',{},'new')]).flat()),el('small',{class:'why sure'},icon('check'),s.settled?s.how:`${c.source}: ${c.why}`))),button)}
    const tickbox=s=>el('button',{class:'ck',role:'checkbox','aria-checked':String(chosen.has(s.id)),'aria-label':'Select '+s.file,onclick:()=>toggle(s.id)},icon('check')),all=st=>{const ids=of(st).map(s=>s.id),on=ids.every(i=>chosen.has(i));return el('button',{class:'lnk',onclick:()=>{ids.forEach(i=>on?chosen.delete(i):chosen.add(i));bulk('scene',true);newPage()}},on?'Select none':'Select all')}
    const part=(st,t,help,make,action)=>{const k=of(st);return k.length>0&&el('section',{class:'npart','data-part':st},el('h2',{},t,' ',el('span',{class:'n'},k.length),all(st)),el('p',{class:'mock'},help),action&&el('div',{class:'nact'},action(k)),k.map(make))},does=(k,add)=>{const p=people(k);return add&&p.length>0&&el('span',{},`Also adds ${p.length===1?'a performer':p.length+' performers'} you don’t have yet: ${p.join(', ')}.`)}
    main.replaceChildren(el('div',{class:'newp'},el('div',{class:'head'},el('h1',{},'New scenes'),el('button',{class:'do',onclick:()=>say('In the real version this looks through your folders for new files.')},'Scan now')),el('p',{class:'mock'},'An example made from your newest scenes. Nothing is looked up or saved.'),
      el('div',{class:'auto'},el('b',{},'When a scan finds new files'),el('div',{class:'seg',role:'group','aria-label':'When a scan finds new files'},SCANNED.map(([v,t])=>el('button',{'aria-pressed':String(scan()===v),onclick:()=>{tried.scanned=v;last=null;stop();again()}},t))),el('p',{},{auto:'Certain matches are filled in right away. The rest waits here.',ask:'Details are looked up, but nothing is filled in until you say so.',no:'New files are only listed. You choose when to look them up.'}[scan()])),
      last&&el('div',{class:'strip',role:'status'},el('b',{},last.text),last.any&&el('button',{class:'do',onclick:last.undo},'Undo all')),
      part('raw','Not looked up yet','Find details for all of them, or select some.',s=>el('div',{class:'nw one','data-id':s.id},tickbox(s),file(s),el('button',{class:'do',onclick:()=>addMany([s])},'Find details')),k=>[el('button',{class:'do main',onclick:()=>findAll('scene',k.length,()=>addMany(k,{chosenFields:true}))},icon('search'),`Find details for ${k.length===1?'it':'all '+k.length}`)]),
      part('ready','Ready to add','Each of these has one certain match.',s=>result(s,el('div',{class:'two1'},el('button',{class:'do',onclick:()=>edit(s)},'Check'),el('button',{class:'do',onclick:()=>addMany([s])},'Add'))),k=>[el('button',{class:'do main',onclick:()=>addMany(k)},icon('check'),`Add details to ${k.length===1?'it':'all '+k.length}`),el('button',{class:'do',onclick:()=>findAll('scene',k.length,()=>addMany(k,{chosenFields:true}))},'Choose what to add'),does(k,true)]),
      part('choice','Which one is it?','More than one scene could be this file, or the match isn’t certain.',s=>el('div',{class:'nw','data-id':s.id},el('div',{class:'nrow'},tickbox(s),file(s)),el('div',{class:'cands'},s.found.map(c=>cand(c,'scene',c=>settle(s,c),'Use this')),el('button',{class:'lnk',onclick:()=>edit(s)},'None of these')))),
      part('none','Nothing found',named()==='no'?'The file isn’t known. Search by name, paste a link, or fill it in yourself.':'Neither the file nor its name led anywhere. Try other words, paste a link, or fill it in yourself.',s=>el('div',{class:'nw one','data-id':s.id},tickbox(s),file(s),el('button',{class:'do',onclick:()=>edit(s)},'Fill in'))),
      part('done','Filled in',scan()==='auto'?'These were certain or chosen by you, so they need nothing more.':'These need nothing more.',s=>result(s,el('button',{class:'do',onclick:()=>{if(s.settled){last=null;unsettle(s);again()}else edit(s,{title:'Edit scene',fresh:false})}},s.settled?'Undo':'Edit')))))
    scrollTo(0,y);bulk.kind&&paint()
  }
  // Choosing several, and what can be done with them together.
  const chosen=new Set(),bar=el('div',{id:'bulk',role:'region','aria-label':'Selected',hidden:true});document.body.append(bar);let whole=0
  const marks=new MutationObserver(()=>paint()),total=()=>+(document.querySelector('.head .n')?.textContent||'0').replace(/\D/g,'')
  function paint(){main.querySelectorAll('[data-id]').forEach(c=>{const on=!!whole||chosen.has(+c.dataset.id);c.classList.toggle('picked1',on);c.querySelector('.ck')?.setAttribute('aria-checked',String(on))})}
  function toggle(i){if(whole){whole=0;chosen.clear()}chosen.has(i)?chosen.delete(i):chosen.add(i);bulk(bulk.kind||'scene',bulk.fresh??true)}
  function bulk(kind,isNew=false){
    bulk.kind=kind;bulk.fresh=isNew;const n=whole||chosen.size,word=k=>kind==='scene'?k===1?'scene':'scenes':k===1?'performer':'performers';if(isNew&&!n)return stop()
    document.documentElement.toggleAttribute('data-choosing',!isNew);bar.hidden=false;const mine=isNew?fresh.filter(s=>chosen.has(s.id)):[],is=(...w)=>mine.filter(s=>w.includes(where(s))),pickable=is('choice','ready'),ask=isNew?is('raw','none'):null,t=total()
    bar.replaceChildren(el('b',{},n?`${num(n)} selected`:`Tap the ${word(2)} you want`),el('div',{},...[!isNew&&!whole&&t>chosen.size&&el('button',{class:'do',onclick:()=>{whole=t;bulk(kind,isNew)}},`All ${num(t)}`),
      pickable.length&&el('button',{class:'do',onclick:()=>addMany(pickable,{first:true})},is('choice').length?`Use first suggestion${pickable.length>1?'s':''}`:'Add details'),
      n>0&&el('button',{class:'do',onclick:()=>editor(kind==='scene'?'bulk':'people',0,{title:`Edit ${num(n)} ${word(n)}`,save:`Save ${num(n)}`,help:'Changes all of them. What you leave empty stays as it is.',draft:{now:{},found:[]}})},'Edit'),
      n>0&&(!ask||ask.length>0)&&el('button',{class:'do main',onclick:()=>ask?findAll(kind,ask.length,()=>addMany(ask,{chosenFields:true})):findAll(kind,n)},icon('search'),'Find details')].filter(Boolean)),el('button',{class:'ex','aria-label':'Stop selecting',onclick:stop},icon('close')));paint();if(!isNew)marks.observe(main,{childList:true,subtree:true})}
  function stop(){chosen.clear();whole=0;bulk.kind=null;bar.hidden=true;marks.disconnect();document.documentElement.removeAttribute('data-choosing');paint()}
  main.addEventListener('click',e=>{if(!document.documentElement.hasAttribute('data-choosing'))return;const c=e.target.closest('.card[data-id],.person[data-id]');if(c){e.preventDefault();e.stopPropagation();toggle(+c.dataset.id)}},true);addEventListener('hashchange',stop)
  /** Looking up many at once: what may be filled in, and what happens to what is there. */
  const want={scene:['Title','Studio','Date','Performers','Tags','Cover','About','Links'],performer:['Photo','Other names','Born','Country','Height','Measurements','Natural or fake','Hair and eyes','Tattoos and piercings','About','Links']},off={scene:new Set(),performer:new Set()},plan={keep:'keep',people:'full'}
  function findAll(kind,n,start){
    open();const word=kind==='scene'?n===1?'scene':'scenes':n===1?'performer':'performers',seg=(k,opts)=>el('div',{class:'seg'},opts.map(([x,t])=>el('button',{'aria-pressed':String(plan[k]===x),onclick:()=>{plan[k]=x;draw()}},t))),part=(t,help,...k)=>el('section',{class:'fa'},el('h3',{},t),help&&el('p',{},help),...k)
    const draw=()=>dlg.replaceChildren(head(`Find details for ${num(n)} ${word}`),el('div',{class:'ebody'},
      part('Fill in',null,el('div',{class:'sug'},want[kind].map(w=>el('button',{'aria-pressed':String(!off[kind].has(w)),onclick:()=>{off[kind].has(w)?off[kind].delete(w):off[kind].add(w);draw()}},!off[kind].has(w)&&icon('check'),w)))),
      part('If there is a value already','What a person typed is kept either way.',seg('keep',[['keep','Keep it'],['replace','Replace it']])),
      kind==='scene'&&!off.scene.has('Performers')&&part('Performers you don’t have yet','Somebody known by a first name only always waits for you.',seg('people',[['full','Add with details'],['name','Name only'],['no','Leave out']])),
      part('Only certain matches are used',kind==='scene'?'Unclear ones are listed under New scenes, so nothing is guessed. The whole run can be undone.':'If several people share a name, you choose. The whole run can be undone.')),
      el('div',{class:'efoot'},el('button',{class:'do',onclick:close},'Cancel'),el('button',{class:'do main',disabled:off[kind].size===want[kind].length,onclick:()=>{close();stop();setTimeout(()=>start?start():say('In the real version this now runs in the background.'),60)}},'Start')));draw()}
  const buttons=(kind,item)=>el('div',{class:'edits'},el('button',{class:'do',onclick:()=>editor(kind,item,{find:true})},icon('search'),'Find details'),el('button',{class:'do',onclick:()=>editor(kind,item)},'Edit'))
  return{bulk,findAll,stop,editor,addPerformer,newPage,buttons,badge,say}
}
