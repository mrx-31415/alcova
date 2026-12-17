// One editor for scenes and performers. A lookup fills what is empty, and offers the rest to choose.
// In this mockup nothing is looked up anywhere and nothing is saved; the examples come from the library itself.
export function metadata({el,icon,num,get,main,time,day,img,photo,country,opened,refresh}){
  const dlg=el('dialog',{id:'edit'}),note=el('div',{id:'note',role:'status'});document.body.append(dlg,note);let gone=0,before=null
  const say=t=>{(dlg.open?dlg:document.body).append(note);note.textContent=t;note.classList.add('on');clearTimeout(gone);gone=setTimeout(()=>note.classList.remove('on'),3200)}
  const open=()=>{if(!dlg.open){before=location.hash;history.pushState(null,'');dlg.showModal();document.querySelector('.player video')?.pause()}}
  const close=()=>{if(dlg.open){dlg.close();history.back()}}
  dlg.oncancel=e=>{e.preventDefault();close()};addEventListener('popstate',()=>dlg.open&&dlg.close())
  const pic=c=>el('span',{class:'pic'},img('/d/cover/'+c,'200px')),who=p=>photo({name:p.name,pic:p.pic},'90px')
  const F={scene:[['title','Title','text'],['studio','Studio','one'],['date','Released','date'],['performers','Performers','many'],['tags','Tags','many'],['details','About','long'],['code','Code','text'],['urls','Links','links']],
    performer:[['name','Name','text'],['aliases','Other names','words'],['birthdate','Born','date'],['country','Country','text'],['height','Height, cm','text'],['measurements','Measurements','text'],['type','Breasts are','pick',['Natural','Fake']],['hair_color','Hair','text'],['eye_color','Eyes','text'],['tattoos','Tattoos','text'],['piercings','Piercings','text'],['details','About','long'],['urls','Links','links']]}
  const none=v=>v==null||v===''||Array.isArray(v)&&!v.length,id=x=>x?.id??x,list=t=>t==='many'||t==='links'||t==='words',same=(a,b)=>JSON.stringify(a?.name??a)===JSON.stringify(b?.name??b),show=(k,v)=>k==='birthdate'||k==='date'?day(v):v?.name??String(v)
  const head=(t,k)=>el('div',{class:'ehead'},el('h2',{},t),el('button',{class:'ex','aria-label':'Close',onclick:close},icon('close')))
  /** What a candidate looks like, with why it was found. */
  const cand=(c,kind,use,text)=>{const f=c.fields;return el('div',{class:'cand is-'+kind},kind==='scene'?pic(f.cover):who({name:f.name,pic:f.photo}),el('div',{},el('b',{},f.title||f.name||'Untitled'),el('small',{},(kind==='scene'?[f.studio?.name,day(f.date),f.performers.slice(0,3).map(p=>p.name).join(', ')]:[day(f.birthdate),f.country&&country(f.country)]).filter(Boolean).join(' · ')),el('small',{class:c.sure?'why sure':'why'},c.sure&&icon('check'),`${c.source}: ${c.why}`)),el('button',{class:'do',onclick:e=>use(c,e)},text))}
  async function editor(kind,item,o={}){
    open();dlg.replaceChildren(head('…'));const d=o.draft||await get(`/d/draft/${kind}/${item}${o.find?'?gaps=1':o.fresh?'?fresh=1':''}`).catch(()=>null);if(!dlg.open)return;if(!d)return dlg.replaceChildren(head('Couldn’t open this'))
    const v=structuredClone(d.now),added={},took={};let offer=null,looking=false
    const take=c=>{offer=c;let n=0;for(const[k,,t]of F[kind]){const x=c.fields[k];if(none(x))continue
        if(list(t)){const has=new Set((v[k]||[]).map(id)),more=x.filter(y=>!has.has(id(y)));if(more.length){v[k]=[...v[k]||[],...more];added[k]=new Set(more.map(id));n++}}else if(none(v[k])){v[k]=x;took[k]=c.source;n++}}
      const p=kind==='scene'?'cover':'photo';if(!v[p]&&c.fields[p]){v[p]=c.fields[p];took[p]=c.source;n++}say(n?`Filled in ${n} ${n===1?'field':'fields'}. Check them, then save.`:'Nothing to add: everything already matches.')}
    const draw=()=>{
      const y=dlg.querySelector('.ebody')?.scrollTop||0,field=([k,name,t,opts])=>{
        const x=v[k],src=took[k],other=offer&&!list(t)&&!none(offer.fields[k])&&!same(offer.fields[k],x)?offer.fields[k]:null,set=n=>{v[k]=n;delete took[k]},i={id:'e-'+k,onchange:e=>{set(e.target.value);draw()}}
        const input=t==='long'?(()=>{const a=el('textarea',{...i,rows:4});a.value=x||'';return a})():t==='pick'?el('div',{class:'seg'},[...opts,'Not known'].map(o=>el('button',{type:'button','aria-pressed':String((x||'Not known')===o),onclick:()=>{set(o==='Not known'?null:o);draw()}},o)))
          :t==='text'||t==='date'?(()=>{const a=el('input',{...i,type:'text',placeholder:t==='date'?'YYYY-MM-DD':null,autocomplete:'off'});a.value=x??'';return a})():chipField(k,t,x)
        return el('div',{class:'ef'+(src?' got':'')},el('label',{for:'e-'+k},name,src&&el('small',{},'From '+src)),el('div',{},input,src&&el('button',{class:'undo',onclick:()=>{set(d.now[k]??null);draw()}},'Undo'),other&&el('p',{class:'other'},`${offer.source} says: `,el('b',{},show(k,other)),el('button',{onclick:()=>{v[k]=other;took[k]=offer.source;draw()}},'Use'))))}
      const chipField=(k,t,x)=>{
        const items=t==='one'?(x?[x]:[]):x||[],kindOf={studio:'studio',performers:'performers',tags:'tags'}[k],box=el('div',{class:'cf'}),sug=el('div',{class:'sug'}),put=n=>{if(t==='one')v[k]=n;else if(!items.some(y=>id(y)===id(n)))v[k]=[...items,n];delete took[k];draw();dlg.querySelector('#e-'+k)?.focus()}
        const inp=el('input',{id:'e-'+k,type:'text',autocomplete:'off',placeholder:t==='one'&&items.length?'Change':t==='links'?'Paste a link':'Add',onkeydown:e=>{if(e.key==='Enter'){e.preventDefault();const q=inp.value.trim();if(q)(sug.querySelector('button')||{click:()=>put(kindOf?{id:'new:'+q,name:q,fresh:true}:q)}).click()}},oninput:async()=>{const q=inp.value.trim();if(!kindOf)return;if(!q)return sug.replaceChildren();const r=(await get('/d/find?q='+encodeURIComponent(q)))[kindOf];if(inp.value.trim()!==q)return;sug.replaceChildren(...r.slice(0,5).map(y=>el('button',{type:'button',onclick:()=>put({id:y.id,name:y.name,pic:y.pic})},y.name,el('i',{},num(y.scenes)))),...r.some(y=>y.name.toLowerCase()===q.toLowerCase())?[]:[el('button',{type:'button',onclick:()=>put({id:'new:'+q,name:q,fresh:true})},`Add “${q}” as new`)])}})
        box.append(...items.map(y=>el('span',{class:'ec'+(added[k]?.has(id(y))?' got':'')},k==='performers'&&who(y),el('span',{},t==='links'?String(y).replace(/^https?:\/\/(www\.)?/,''):y.name??y),y.fresh&&el('em',{title:'Is added to the library with everything found'},'new'),el('button',{type:'button','aria-label':'Remove '+(y.name??y),onclick:()=>{v[k]=t==='one'?null:items.filter(z=>z!==y);draw()}},icon('close')))),inp);return el('div',{},box,sug)}
      const p=kind==='scene'?'cover':'photo',q=el('input',{type:'text','aria-label':'Look up',value:o.query??(v.title||v.name||d.file||''),placeholder:'Name, title or link',onkeydown:e=>e.key==='Enter'&&look()})
      const look=()=>{looking=true;draw()}
      const found=looking&&el('div',{class:'cands'},d.found.length?d.found.map(c=>cand(c,kind,c=>{take(c);looking=false;draw()},'Use this')):el('p',{class:'mock'},'Nothing found. Try other words, or paste a link to the page.'))
      dlg.replaceChildren(head(o.title||(kind==='scene'?'Edit scene':'Edit performer')),el('div',{class:'ebody'},
        (o.find||o.fresh)&&el('p',{class:'mock'},o.find?'Example: some details are left out here to show how they get filled in.':'Example: nothing is really looked up or saved.'),
        el('div',{class:'lookup'},q,el('button',{class:'do main',onclick:look},icon('search'),'Find details')),kind==='scene'&&!looking&&el('p',{class:'hint2'},'The file itself is checked first, so the words only matter if that finds nothing.'),found,
        el('div',{class:'epic is-'+kind},v[p]?kind==='scene'?pic(v[p]):who({name:v.name||'?',pic:v[p]}):el('span',{class:kind==='scene'?'pic':'photo'}),el('div',{},took[p]&&el('small',{},'From '+took[p]),el('button',{class:'do',onclick:()=>say(kind==='scene'?'In the real version: pick a moment of the video, or a file.':'In the real version: pick from the photos found, or a file.')},kind==='scene'?'Change cover':'Change photo'))),
        ...F[kind].map(field)),el('div',{class:'efoot'},d.file&&el('small',{},d.file),el('button',{class:'do',onclick:close},'Cancel'),el('button',{class:'do main',onclick:()=>{o.done?.();close();setTimeout(()=>say('This is a mockup, so nothing was saved.'),60)}},o.save||'Save')))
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
  // New scenes: what was filled in, and what needs a person.
  let fresh=null;const load=async()=>fresh||=await get('/d/new'),waiting=()=>fresh.filter(s=>s.state!=='done').length
  const badge=()=>load().then(()=>document.querySelectorAll('.newn').forEach(e=>{const n=waiting();e.hidden=!n;if(!e.classList.contains('dot'))e.textContent=n})).catch(()=>{})
  async function newPage(){
    await load();main.dataset.frame='new';const settle=(s,c)=>{s.was=s.state;s.state='done';s.pick=c;s.how='Chosen by you';newPage();badge()},back=s=>{s.state=s.was||'none';s.was=null;newPage();badge()}
    const file=s=>el('div',{class:'nfile'},pic(s.id),el('div',{},el('b',{class:'fn'},s.file),el('small',{},[time(s.duration),s.height>=2000?'4K':s.height&&s.height+'p'].filter(Boolean).join(' · ')))),edit=(s,o)=>editor('scene',s.id,{title:'New scene',fresh:true,done:()=>s.state!=='done'&&settle(s,s.found[0]),...o})
    const part=(t,help,k)=>k.length>0&&el('section',{class:'npart'},el('h2',{},t,' ',el('span',{class:'n'},k.length)),el('p',{class:'mock'},help),k),of=x=>fresh.filter(s=>s.state===x),y=scrollY
    main.replaceChildren(el('div',{class:'newp'},el('div',{class:'head'},el('h1',{},'New scenes')),el('p',{class:'mock'},'An example made from your newest scenes. Nothing is looked up or saved.'),
      part('Which one is it?','More than one scene could be this file.',of('choice').map(s=>el('div',{class:'nw'},file(s),el('div',{class:'cands'},s.found.map(c=>cand(c,'scene',c=>settle(s,c),'Use this')),el('button',{class:'lnk',onclick:()=>edit(s)},'None of these'))))),
      part('Nothing found','Search with other words, paste a link, or fill it in yourself.',of('none').map(s=>el('div',{class:'nw one'},file(s),el('button',{class:'do',onclick:()=>edit(s)},'Fill in')))),
      part('Filled in','These were certain, so they need nothing from you.',of('done').map(s=>{const f=(s.pick||s.found[0]).fields;return el('div',{class:'nw one done'},el('a',{class:'nfile',href:'#/scene/'+s.id},pic(s.id),el('div',{},el('b',{},f.title||'Untitled'),el('small',{},[f.studio?.name,day(f.date)].filter(Boolean).join(' · ')),el('small',{},f.performers.map((p,i)=>[i?', ':'',p.name,p.fresh&&el('em',{},'new')]).flat()),el('small',{class:'why sure'},icon('check'),s.how||`${s.found[0].source}: ${s.found[0].why}`))),el('button',{class:'do',onclick:()=>s.was?back(s):edit(s,{title:'Edit scene',fresh:false})},s.was?'Undo':'Edit'))}))))
    scrollTo(0,y)
  }
  const buttons=(kind,item)=>el('div',{class:'edits'},el('button',{class:'do',onclick:()=>editor(kind,item,{find:true})},icon('search'),'Find details'),el('button',{class:'do',onclick:()=>editor(kind,item)},'Edit'))
  return{editor,addPerformer,newPage,buttons,badge,say}
}
