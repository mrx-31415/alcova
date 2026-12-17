import {play} from '/stream.js'
import {player} from '/player.js'
const root=document.documentElement,$=s=>document.querySelector(s),side=$('#side'),main=$('#main'),qbox=$('#q')
const el=(t,p={},...k)=>{const e=document.createElement(t);for(const[a,v]of Object.entries(p)){if(v==null||v===false)continue;if(a.startsWith('on'))e.addEventListener(a.slice(2),v);else if(a==='class')e.className=v;else e.setAttribute(a,v===true?'':v)}e.append(...k.flat().filter(x=>x!=null&&x!==false));return e}
const icon=n=>{const s=document.createElementNS('http://www.w3.org/2000/svg','svg'),u=document.createElementNS('http://www.w3.org/2000/svg','use');u.setAttribute('href','#i-'+n);s.append(u);return s}
const get=async(u,b)=>{const r=await fetch(u,b?{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(b)}:{});if(!r.ok)throw new Error(r.status+' '+await r.text());return r.json()}
const num=n=>n.toLocaleString('en'),time=s=>{if(s==null)return'';s=Math.round(s);const h=s/3600|0,m=(s/60|0)%60,x=String(s%60).padStart(2,'0');return h?`${h}:${String(m).padStart(2,'0')}:${x}`:`${m}:${x}`}
const MON='Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split(' '),day=d=>{if(!d)return'';const[y,m,x]=d.slice(0,10).split('-');return[x&&+x,m&&MON[m-1],y].filter(Boolean).join(' ')}
const age=(b,at)=>{if(!b)return null;const[y,m=1,d=1]=b.slice(0,10).split('-').map(Number),n=at?at.slice(0,10).split('-').map(Number):[new Date().getFullYear(),new Date().getMonth()+1,new Date().getDate()];return n[0]-y-((n[1]||1)<m||((n[1]||1)===m&&(n[2]||1)<d)?1:0)}
const land=new Intl.DisplayNames(['en'],{type:'region'}),country=c=>{try{return/^[A-Z]{2}$/.test(c)?land.of(c):c}catch{return c}}
const stars=r=>r?el('span',{class:'stars','aria-label':`Rated ${(r/20).toFixed(1)} of 5`},'★ '+(r/20).toFixed(1)):null

// What is shown. Scenes are filtered by the server, performers here.
const blank=()=>({q:'',chips:[],any:{},minutes:0,height:0,unplayed:false,sort:'date'}),pblank=()=>({q:'',chips:[],any:{},from:'',to:'',fav:false,sort:'scenes'})
let S=blank(),P=pblank(),page='',people=null,run=0,serial=0,again=null,leave=null,watcher=null,detail=null
const state=()=>page==='performers'?P:S,refresh=()=>page==='performers'?performers():scenes()
// A scene has one studio and a person one hair colour, so several of those always mean "any of these".
const ONE=new Set(['studio','cup','hair','country','height','breasts','butt','shape']),anyOf=(v,kind)=>ONE.has(kind)||!!v.any[kind],ins=(v,kind)=>v.chips.filter(c=>c.kind===kind&&!c.not)
const query=(v,extra,without)=>{const all=extra?[extra]:[],f=(kind,value)=>({field:kind,op:'any',value,children:true})
  for(const kind of['tags','performers','studio']){const a=ins(v,kind).map(c=>c.id);if(a.length&&kind!==without)anyOf(v,kind)?all.push(f(kind,a)):a.forEach(i=>all.push(f(kind,[i])));v.chips.filter(c=>c.kind===kind&&c.not).forEach(c=>all.push({not:f(kind,[c.id])}))}
  if(v.minutes)all.push({field:'duration',op:'gte',value:v.minutes*60});if(v.height)all.push({field:'height',op:'gte',value:v.height});if(v.unplayed)all.push({field:'play_count',op:'eq',value:0});return{filter:{all},q:v.q,sort:v.sort,desc:v.sort!=='title',seed:7}}

const img=(u,sizes)=>el('img',{srcset:[480,960,1440].map(w=>`${u}?w=${w} ${w}w`).join(),sizes,src:u+'?w=960',alt:'',loading:'lazy',decoding:'async'})
function sceneCard(s,born){
  const pic=el('span',{class:'pic'},img('/d/cover/'+s.id,'(max-width:760px) 94vw, 400px'),el('span',{class:'len'},(s.height>=2000?'4K  ':'')+time(s.duration)))
  if(s.has_preview&&matchMedia('(hover:hover)').matches){let t=0,v=null;pic.addEventListener('mouseenter',()=>t=setTimeout(()=>{v=el('video',{src:`/api/v1/scenes/${s.id}/preview`,loop:true,playsinline:true});v.muted=true;pic.append(v);v.play().catch(()=>{})},130));pic.addEventListener('mouseleave',()=>{clearTimeout(t);if(v){v.pause();v.removeAttribute('src');v.load();v.remove();v=null}})}
  const at=born&&s.date?age(born,s.date):null
  return el('article',{class:'card','data-id':s.id},
    el('a',{class:'cover',href:'#/scene/'+s.id,'aria-label':s.title||'Untitled'},pic),
    el('div',{class:'text'},
      el('p',{class:'from'},s.studio&&el('button',{onclick:()=>pick('studio',s.studio)},s.studio.name),s.date&&el('time',{},day(s.date)),at!=null&&el('span',{class:'age'},`age ${at}`)),
      el('h3',{},s.title||'Untitled'),
      el('p',{class:'who'},s.performers.slice(0,4).map((p,i)=>[i?', ':'',el('a',{href:'#/performer/'+p.id},p.name)]).flat(),s.performers.length>4&&` +${s.performers.length-4}`)))
}
async function grid(box,q,born,onTotal){
  const me=run=++serial;watcher?.disconnect();let off=0,total=1,busy=false,g=null
  const old=new Map([...box.querySelectorAll('.card')].map(c=>[c.dataset.id,c])),end=el('div',{class:'end'}),card=s=>old.get(String(s.id))||sceneCard(s,born)
  const more=async()=>{if(busy||off>=total||me!==run)return;busy=true
    try{const r=await get('/api/v1/scenes/query',{...q,offset:off,limit:60});if(me!==run)return
      const c=r.items.map(card)
      if(!g){await ready(c.slice(0,12));if(me!==run)return;g=el('div',{class:'grid'});g.append(...c);box.replaceChildren(g,end)}else g.append(...c)
      total=r.total;if(!off)onTotal(total);off+=r.items.length;if(!total)end.textContent='No scenes match. Remove a filter to see more.'
    }catch(e){if(me!==run)return;end.textContent="Couldn't load scenes: "+e.message;total=0;if(!g)box.replaceChildren(end)}
    finally{busy=false}if(me===run&&off<total&&end.getBoundingClientRect().top<innerHeight+1200)more()}
  await more();if(me!==run)return
  again=()=>{run=me;watcher=new IntersectionObserver(e=>e[0].isIntersecting&&more(),{rootMargin:'1200px'});watcher.observe(end)};again()
}
/** Waits for the first pictures so they appear together, but never long. */
const ready=cards=>Promise.race([new Promise(r=>setTimeout(r,250)),Promise.all(cards.filter(c=>!c.isConnected).map(c=>{const i=c.querySelector('img');if(!i)return;i.loading='eager';return i.decode().catch(()=>{})}))])
/** Includes or excludes something; asking for what it already is takes it away. */
function choose(kind,t,not){const v=state(),c=v.chips.find(c=>c.kind===kind&&c.id===t.id);if(!c)v.chips.push({kind,id:t.id,name:t.name,not});else if(!!c.not===not)v.chips=v.chips.filter(x=>x!==c);else c.not=not;refresh()}
function pick(kind,t){if(page!=='scenes'){S=blank();S.chips=[{kind,id:t.id,name:t.name,not:false}];location.hash='#/scenes'}else{S.chips=S.chips.filter(c=>c.kind!==kind||c.id!==t.id);choose(kind,t,false);scrollTo(0,0)}}
/** One list of things to include or exclude. What is chosen stays at the top. */
const typed={}
function chooser(kind,name,items){
  const v=state(),key=page+kind,chosen=v.chips.filter(c=>c.kind===kind),count=new Map(items.map(x=>[x.id,x.count])),ul=el('ul')
  const row=(x,c)=>el('li',{class:c?(c.not?'out':'in'):null},el('button',{class:'yes','data-key':kind+x.id,'aria-pressed':String(!!c&&!c.not),title:'Include',onclick:()=>choose(kind,x,false)},el('span',{class:'mark'},c&&!c.not&&icon('check')),el('span',{class:'what'},x.name),!c?.not&&count.has(x.id)&&el('i',{},num(count.get(x.id)))),el('button',{class:'no','aria-pressed':String(!!c?.not),'aria-label':'Exclude '+x.name,title:'Exclude',onclick:()=>choose(kind,x,true)},icon('minus')))
  const draw=()=>{const t=(typed[key]||'').toLowerCase(),rest=items.filter(x=>!chosen.some(c=>c.id===x.id)&&x.name.toLowerCase().includes(t));ul.replaceChildren(...chosen.map(c=>row(c,c)),...rest.slice(0,t?20:7).map(x=>row(x)));if(t&&!rest.length)ul.append(el('li',{class:'none'},'Nothing found'))}
  const box=el('section',{},el('h4',{},name));if(!ONE.has(kind)&&ins(v,kind).length>1)box.append(el('div',{class:'seg small'},[[false,'All of these'],[true,'Any of these']].map(([a,t])=>el('button',{'aria-pressed':String(!!v.any[kind]===a),onclick:()=>{v.any[kind]=a;refresh()}},t))))
  if(items.length>7||typed[key]){const i=el('input',{type:'search','data-key':'find'+kind,placeholder:'Find '+name.toLowerCase(),'aria-label':'Find '+name.toLowerCase(),oninput:e=>{typed[key]=e.target.value.trim();draw()}});i.value=typed[key]||'';box.append(i)}
  draw();box.append(ul);return box
}
/** Changes the panel without losing the place or the focus in it. */
function fill(...k){const y=side.scrollTop,a=document.activeElement,key=side.contains(a)&&a.dataset.key,at=key&&a.selectionStart;side.replaceChildren(...k);side.scrollTop=y;if(key){const e=[...side.querySelectorAll('[data-key]')].find(e=>e.dataset.key===key);e?.focus({preventScroll:true});if(e&&at!=null)try{e.setSelectionRange(at,at)}catch{}}}
const tick=(t,on,set)=>el('section',{},el('label',{class:'tick'},(()=>{const i=el('input',{type:'checkbox',onchange:e=>set(e.target.checked)});i.checked=on;return i})(),t))
const chips=v=>v.chips.map(c=>el('span',{class:'chip'+(c.not?' not':'')},el('button',{title:c.not?'Include instead':'Exclude instead',onclick:()=>{c.not=!c.not;refresh()}},(c.not?'Not ':'')+c.name),el('button',{'aria-label':'Remove '+c.name,onclick:()=>{v.chips=v.chips.filter(x=>x!==c);refresh()}},icon('close'))))
const select=(label,v,opts,set)=>el('label',{class:'sel'},el('span',{},label),(()=>{const s=el('select',{onchange:e=>set(e.target.value)},opts.map(([a,b])=>el('option',{value:a},b)));s.value=v;return s})())
const active=()=>page==='performers'?P.chips.length+!!P.from+!!P.to+P.fav:S.chips.length+!!S.minutes+!!S.height+S.unplayed
function badge(){const n=active();$('#count').hidden=!n;$('#count').textContent=n}

const frame=(name,title,sorts,sort)=>{if(main.dataset.frame!==name){main.dataset.frame=name;main.replaceChildren(el('div',{class:'head'},el('h1',{},title+' ',el('span',{class:'n'})),el('div',{class:'chips'}),select('Sort','',sorts,sort)),el('div',{class:'box'}));side.replaceChildren()}return{n:$('.head .n'),chips:$('.head .chips'),sort:$('.head select'),box:$('#main>.box')}}
function scenes(){
  badge();const f=frame('scenes','Scenes',[['date','Release date'],['created_at','Newest added'],['rating','Rating'],['duration','Length'],['title','Title'],['random','Shuffled']],v=>{S.sort=v;scenes()})
  f.sort.value=S.sort;f.chips.replaceChildren(...chips(S))
  grid(f.box,query(S),null,t=>f.n.textContent=num(t));filters()
}
let fid=0,F={tags:[],performers:[],studio:[]}
async function filters(){
  const me=++fid,seg=(k,o)=>el('div',{class:'seg'},o.map(([v,t])=>el('button',{'data-key':k+v,'aria-pressed':String(S[k]===v),onclick:()=>{S[k]=v;scenes()}},t)))
  const draw=()=>fill(top('Filter'),chooser('tags','Tags',F.tags),chooser('performers','Performers',F.performers),chooser('studio','Studios',F.studio),el('section',{},el('h4',{},'Length'),seg('minutes',[[0,'Any'],[10,'10+'],[30,'30+'],[60,'60+ min']])),el('section',{},el('h4',{},'Quality'),seg('height',[[0,'Any'],[720,'720p+'],[1080,'1080p+'],[2000,'4K']])),tick('Not watched yet',S.unplayed,v=>{S.unplayed=v;scenes()}))
  draw()
  // Where "any of these" holds, more choices widen the result, so their counts leave out what is chosen there.
  const kinds=['tags','performers','studio'],wide=kinds.filter(k=>anyOf(S,k)&&ins(S,k).length),ask=w=>get('/api/v1/scenes/facets',{...query(S,null,w),limit:5000})
  const[f,...more]=await Promise.all([ask(),...wide.map(ask)]);if(me!==fid||page!=='scenes')return
  wide.forEach((k,i)=>f[k]=more[i][k]);for(const k of kinds)F[k]=(f[k]||[]).filter(x=>!x.name.startsWith('['));draw()
}
const top=t=>el('div',{class:'top'},el('h2',{},t),el('button',{onclick:()=>{for(const k in typed)delete typed[k];qbox.value='';if(page==='performers')P=pblank();else S=blank();refresh()}},'Clear'),el('button',{class:'x','aria-label':'Close',onclick:()=>panel(false)},icon('close')))

async function performers(){
  badge();const me=run=++serial;if(!people){const d=await get('/d/performers');people=d.people.map(p=>({...p,age:age(p.birthdate,p.death_date)}));people.names=d.tags}if(me!==run)return
  const cap=x=>x[0].toUpperCase()+x.slice(1),t=P.q.toLowerCase(),of={cup:p=>p.cup?[p.cup]:[],hair:p=>p.hair?[p.hair.toLowerCase()]:[],country:p=>p.country?[p.country]:[],tags:p=>p.tags,...Object.fromEntries(['height','breasts','butt','shape'].map(k=>[k,p=>p.body[k]?[p.body[k]]:[]]))},ORDER='Petite Small Average Medium Tall Large'.split(' ').concat('Very large')
  const fits=(p,without)=>(!t||p.name.toLowerCase().includes(t))&&(!P.from||p.age!=null&&p.age>=+P.from)&&(!P.to||p.age!=null&&p.age<=+P.to)&&(!P.fav||p.favorite)&&Object.keys(of).every(k=>{const has=of[k](p),a=ins(P,k);return!P.chips.some(c=>c.kind===k&&c.not&&has.includes(c.id))&&(k===without||!a.length||(anyOf(P,k)?a.some(c=>has.includes(c.id)):a.every(c=>has.includes(c.id))))})
  const last=(x,y,k,d)=>(x[k]==null)-(y[k]==null)||d*(x[k]-y[k]),a=people.filter(p=>fits(p)).sort((x,y)=>(P.sort==='name'?0:P.sort==='young'?last(x,y,'age',1):P.sort==='old'?last(x,y,'age',-1):last(x,y,P.sort,-1))||x.name.localeCompare(y.name))
  const f=frame('performers','Performers',[['scenes','Most scenes'],['name','Name'],['rating','Rating'],['young','Youngest'],['old','Oldest'],['height','Tallest']],v=>{P.sort=v;performers()});f.sort.value=P.sort;f.n.textContent=num(a.length);f.chips.replaceChildren(...chips(P))
  const list=(k,name)=>{const m=new Map();for(const p of people)if(fits(p,anyOf(P,k)&&k))for(const v of of[k](p))m.set(v,(m.get(v)||0)+1);return chooser(k,name,[...m].map(([id,count])=>({id,count,name:k==='tags'?people.names[id]:k==='country'?country(id):k==='hair'?cap(id):id})).filter(x=>x.name).sort((x,y)=>ORDER.includes(x.id)?ORDER.indexOf(x.id)-ORDER.indexOf(y.id):k==='cup'?x.id[0].localeCompare(y.id[0])||x.id.length-y.id.length:y.count-x.count))}
  const years=(k,l)=>el('input',{type:'number','data-key':k,min:18,max:99,inputmode:'numeric',placeholder:l,'aria-label':'Age '+l.toLowerCase(),value:P[k],onchange:e=>{P[k]=e.target.value;performers()}})
  fill(top('Filter'),el('section',{},el('h4',{},'Age'),el('div',{class:'two'},years('from','From'),years('to','To'))),list('height','Height'),list('shape','Shape'),list('breasts','Breasts'),list('cup','Cup'),list('butt','Butt'),list('hair','Hair'),list('country','Countries'),list('tags','Tags'),tick('Favourites only',P.fav,v=>{P.fav=v;performers()}))
  const old=new Map([...f.box.querySelectorAll('.person')].map(c=>[c.dataset.id,c])),g=el('div',{class:'people'}),end=el('div',{class:'end'},a.length?'':'No performers match. Remove a filter to see more.'),card=p=>old.get(String(p.id))||personCard(p),first=a.slice(0,60).map(card);let off=60
  if(old.size){await ready(first.slice(0,21));if(me!==run)return}
  const more=()=>{g.append(...a.slice(off,off+60).map(card));off+=60;if(off<a.length&&end.getBoundingClientRect().top<innerHeight+1200)more()}
  g.append(...first);f.box.replaceChildren(g,end);watcher?.disconnect();again=()=>{run=me;watcher=new IntersectionObserver(e=>e[0].isIntersecting&&off<a.length&&more(),{rootMargin:'1200px'});watcher.observe(end)};again()
}
const photo=(p,w)=>el('span',{class:'photo'},p.pic?(()=>{const i=img('/d/pic/'+p.pic,w);i.onerror=()=>i.replaceWith(el('span',{class:'letter'},p.name[0]));return i})():el('span',{class:'letter'},p.name[0]))
const personCard=p=>el('a',{class:'person','data-id':p.id,href:'#/performer/'+p.id},photo(p,'(max-width:760px) 46vw, 220px'),el('span',{class:'name'},p.name),el('span',{class:'sub'},[p.age!=null&&(p.death_date?`died at ${p.age}`:String(p.age)),`${num(p.scenes)} scenes`].filter(Boolean).join(' · ')),p.rating&&stars(p.rating))

async function performer(id){
  const me=run=++serial;watcher?.disconnect();const p=await get('/d/performer/'+id);if(me!==run)return;main.dataset.frame='performer'
  const a=age(p.birthdate),years=[p.career_start,p.career_end].map(x=>x&&x.slice(0,4)),n=el('span',{class:'n'}),box=el('div')
  const facts=(t,r)=>{r=r.filter(x=>x[1]!=null&&x[1]!=='');return r.length&&el('section',{class:'facts'},el('h4',{},t),el('dl',{},r.map(([k,v])=>el('div',{},el('dt',{},k),el('dd',{},v)))))}
  const m=p.bust?[[`${p.bust}${p.cup||''}`,'Bust'],[p.waist,'Waist'],[p.hips,'Hips']].filter(x=>x[0]):null
  const host=u=>{try{return new URL(u).hostname.replace(/^www\./,'')}catch{return null}},links=[...new Map(p.urls.filter(u=>/^https?:/.test(u)).map(u=>[host(u),u])).entries()]
  const aka=p.aliases.slice(0,5).join(', ')+(p.aliases.length>5?` and ${p.aliases.length-5} more`:'')
  main.replaceChildren(el('div',{class:'hero'},photo(p,'(max-width:760px) 94vw, 380px'),el('div',{class:'id'},
      el('button',{class:'back',onclick:()=>history.length>1?history.back():location.hash='#/performers'},icon('back'),'Back'),
      el('h1',{},p.name),aka&&el('p',{class:'aka'},'Also '+aka),
      el('p',{class:'quick'},a!=null&&el('b',{},p.death_date?`${age(p.birthdate,p.death_date)} at death`:`${a} years`),p.country&&el('span',{},country(p.country)),p.height&&el('span',{},`${p.height} cm`),p.rating&&stars(p.rating)),
      m&&el('div',{class:'sizes'},m.map(([v,k])=>el('div',{},el('b',{},String(v)),el('span',{},k)))),
      el('div',{class:'groups'},facts('About',[['Born',day(p.birthdate)],['Died',day(p.death_date)],['Country',p.country&&country(p.country)],['Ethnicity',p.ethnicity],['Active',years[0]&&`${years[0]} to ${years[1]||'now'}`]]),facts('Looks',[['Hair',p.hair_color],['Eyes',p.eye_color],['Height',p.height&&[`${p.height} cm`,p.body.height?.toLowerCase()].filter(Boolean).join(', ')],['Shape',p.body.shape],['Weight',p.weight&&`${p.weight} kg`],['Breasts',[p.body.breasts,p.fake_tits].filter(Boolean).join(', ').replace(/, (.)/,(m,c)=>', '+c.toLowerCase())],['Butt',p.body.butt],['Tattoos',p.tattoos],['Piercings',p.piercings]])),
      p.details&&el('p',{class:'bio'},p.details),
      links.length>0&&el('p',{class:'links'},links.slice(0,6).map(([h,u])=>el('a',{href:u,target:'_blank',rel:'noreferrer noopener'},h)),links.length>6&&el('span',{},`+${links.length-6}`)))),
    el('div',{class:'head'},el('h2',{},'Scenes ',n),el('div',{class:'chips'})),box)
  detail=q=>grid(box,query({...blank(),q},{field:'performers',op:'any',value:[id]}),p.birthdate,t=>n.textContent=num(t));detail('')
}
const people2=a=>a.length<3?a.join(' and '):a.slice(0,-1).join(', ')+' and '+a.at(-1)
async function scene(id){
  const me=run=++serial;watcher?.disconnect();const[s,x]=await Promise.all([get('/api/v1/scenes/'+id),get('/d/scene/'+id)]);if(me!==run)return
  main.dataset.frame='scene';document.title=(s.title||'Untitled')+' · Alcova'
  const size=s.file?.height>=2000?'4K':s.file?.height?s.file.height+'p':null,who=x.performers.length?x.performers:s.performers,order=g=>g==='FEMALE'?0:1
  const view=player({id,title:s.title||'Untitled',duration:s.duration,ratio:s.file?.width&&s.file.height?s.file.width/s.file.height:16/9,markers:s.markers,sprite:x.sprite,icon,el,time,back:()=>history.length>1?history.back():location.hash='#/scenes'})
  const groups=new Map();for(const t of x.tags.length?x.tags:s.tags.filter(t=>!t.name.startsWith('['))){const g=t.group||'Other';groups.set(g,[...groups.get(g)||[],t])}
  // Groups of one or two would each take a line, so they share the last one.
  const big=[...groups].filter(([g,t])=>g!=='Other'&&t.length>2).sort((a,b)=>b[1].length-a[1].length),small=[...groups].filter(([g,t])=>g==='Other'||t.length<3).flatMap(([,t])=>t),tags=small.length?[...big,[big.length?'Also':'All',small]]:big
  let mine=s.rating?Math.round(s.rating/20):0;const note=el('small',{}),rate=el('div',{class:'rate',role:'group','aria-label':'Your rating'}),draw=()=>rate.replaceChildren(...[1,2,3,4,5].map(n=>el('button',{class:n<=mine?'on':null,'aria-label':`${n} of 5`,'aria-pressed':String(n===mine),onclick:()=>{mine=mine===n?0:n;note.textContent='Not saved in this mockup';draw()}},'★')),note);draw()
  const marks=s.markers.length>0&&el('section',{class:'marks'},el('h2',{},'Moments ',el('span',{class:'n'},s.markers.length)),el('div',{class:'row'},s.markers.map(m=>el('button',{class:'mk','data-t':m.seconds,onclick:()=>{view.seek(m.seconds);if(innerWidth>760)scrollTo({top:0,behavior:'smooth'})}},el('span',{class:'pic'},(()=>{const i=el('img',{src:`/d/moment/${id}/${Math.floor(m.seconds)}`,alt:'',loading:'lazy',decoding:'async'});i.onerror=()=>i.remove();return i})(),el('span',{class:'len'},time(m.seconds))),el('span',{class:'what'},m.title)))))
  const links=[...new Map(x.urls.filter(u=>/^https?:/.test(u)).map(u=>{try{return[new URL(u).hostname.replace(/^www\./,''),u]}catch{return null}}).filter(Boolean))]
  const text=el('p',{class:'about'},s.details),rest=el('div',{class:'row wide'}),more=el('section',{class:'same'},el('h2',{},`More with ${people2(who.slice(0,3).map(p=>p.name))}`),rest)
  main.replaceChildren(el('div',{class:'scene'},el('div',{class:'stage'},view.box),
    el('div',{class:'facts2'},el('p',{class:'from'},s.studio&&el('button',{onclick:()=>pick('studio',s.studio)},s.studio.name),s.date&&el('time',{},day(s.date))),el('h1',{},s.title||'Untitled'),
      el('p',{class:'quick'},[time(s.duration),size,s.play_count>0&&`watched ${s.play_count===1?'once':s.play_count+' times'}`].filter(Boolean).map(t=>el('span',{},t))),rate,
      who.length>0&&el('div',{class:'cast'},[...who].sort((a,b)=>order(a.gender)-order(b.gender)).map(p=>{const a=s.date?age(p.birthdate,s.date):null;return el('a',{class:'fp',href:'#/performer/'+p.id},photo(p,'90px'),el('span',{},p.name,a!=null&&el('small',{},`${a} at the time`)))}))),
    el('div',{class:'under'},marks,s.details&&el('section',{},el('h2',{},'About'),text,s.details.length>420&&(text.classList.add('cut'),el('button',{class:'every',onclick:e=>{text.classList.remove('cut');e.target.remove()}},'Read more'))),
      tags.length>0&&el('section',{class:'tagged'},el('h2',{},'Tags ',el('span',{class:'n'},tags.reduce((n,g)=>n+g[1].length,0))),tags.map(([g,t])=>el('div',{class:'tg'},el('h3',{},g),el('div',{},t.sort((a,b)=>(a.n||0)-(b.n||0)).map(t=>el('button',{class:'ft',onclick:()=>pick('tags',t)},t.name)))))),
      el('section',{class:'file'},el('h2',{},'File'),el('p',{},[s.file?.width&&`${s.file.width} × ${s.file.height}`,s.file?.video_codec,s.file?.audio_codec,s.file?.frame_rate&&`${Math.round(s.file.frame_rate*100)/100} frames/s`,s.file?.size&&`${(s.file.size/1e9).toFixed(2)} GB`].filter(Boolean).join(' · ')),links.length>0&&el('p',{class:'links'},links.slice(0,6).map(([h,u])=>el('a',{href:u,target:'_blank',rel:'noreferrer noopener'},h)))),
      who.length>0&&more)))
  if(s.file?.missing)view.fail('The file is missing from disk.')
  else{const stop=play(view.video,id,view.fail,h=>view.video.dataset.how=h);leave=()=>{view.close();stop()};view.start()}
  view.onmoment(i=>main.querySelectorAll('.mk').forEach((m,k)=>{if(m.classList.toggle('now',k===i)){const r=m.parentElement;r.scrollTo({left:m.offsetLeft-r.offsetLeft-r.clientWidth/2+m.clientWidth/2,behavior:'smooth'})}}))
  if(who.length){const r=await get('/api/v1/scenes/query',{filter:{all:[{field:'performers',op:'any',value:who.filter(p=>p.gender!=='MALE').map(p=>p.id).concat(who.every(p=>p.gender==='MALE')?who.map(p=>p.id):[])}]},q:'',sort:'date',desc:true,offset:0,limit:25});if(me!==run)return;const c=r.items.filter(o=>o.id!==id).slice(0,24);c.length?rest.append(...c.map(o=>sceneCard(o))):more.remove()}
}
function panel(on){root.classList.toggle('open',on);$('#filter').setAttribute('aria-expanded',String(on));if(on)side.querySelector('.x')?.focus({preventScroll:true})}
const kept=new Map(),mark=()=>page==='performers'?JSON.stringify(P):page==='scenes'?JSON.stringify(S):'';let at=null,lastY=0
history.scrollRestoration='manual';addEventListener('scroll',()=>lastY=scrollY,{passive:true})
function go(){
  const[,p,id]=location.hash.split('/')
  if(at!=null&&at!==location.hash&&page!=='scene'&&again){kept.set(at,{main:[...main.childNodes],side:[...side.childNodes],frame:main.dataset.frame,y:lastY,again,detail,mark:mark(),q:qbox.value});if(kept.size>8)kept.delete(kept.keys().next().value)}
  watcher?.disconnect();run=++serial;fid++;leave?.();leave=again=null;at=location.hash
  page=['performers','performer','scene'].includes(p)?p:'scenes';const k=kept.get(at)
  root.dataset.page=page;panel(false);document.querySelectorAll('[data-page]').forEach(a=>a!==root&&a.toggleAttribute('aria-current',page.startsWith(a.dataset.page.slice(0,-1))))
  qbox.placeholder=page==='performers'?'Search performers':page==='performer'?'Search their scenes':'Search scenes';qbox.setAttribute('aria-label',qbox.placeholder)
  if(k&&k.mark===mark()){main.replaceChildren(...k.main);side.replaceChildren(...k.side);main.dataset.frame=k.frame;detail=k.detail;qbox.value=k.q;badge();again=k.again;again();document.title='Alcova';return scrollTo(0,k.y)}
  detail=null;qbox.value=page==='performers'?P.q:page==='scenes'?S.q:'';document.title='Alcova';scrollTo(0,0)
  Promise.resolve(page==='performers'?performers():page==='performer'?performer(+id):page==='scene'?scene(+id):scenes()).catch(e=>{main.dataset.frame='';main.replaceChildren(el('p',{class:'end'},"Couldn't load this page: "+e.message))})
}
let typing=0;qbox.addEventListener('input',()=>{clearTimeout(typing);typing=setTimeout(()=>{const v=qbox.value.trim();if(page==='performers'){P.q=v;performers()}else if(page==='performer')detail?.(v);else if(page==='scenes'){S.q=v;scenes()}else{S=blank();S.q=v;location.hash='#/scenes'}},160)})
const shown=()=>$('#mode').textContent=root.dataset.mode==='dark'?'Light':'Dark'
$('#mode').onclick=()=>{localStorage.mode=root.dataset.mode=root.dataset.mode==='dark'?'light':'dark';shown()}
$('#filter').onclick=$('#dfilter').onclick=()=>panel(!root.classList.contains('open'));$('#veil').onclick=()=>panel(false);
// Search everything. The back button closes it, as people expect on a phone.
const dlg=$('#find'),fq=$('#fq'),found=$('#found');let asked=0,waiting=0
function openFind(){if(dlg.open)return;panel(false);fq.value='';found.replaceChildren(hint());history.pushState(null,'');dlg.showModal();fq.focus()}
const closeFind=()=>{if(dlg.open){dlg.close();history.back()}},hint=()=>el('p',{class:'hint'},'Type a title, a name or a tag. Other names count too.')
const to=(hash,before)=>e=>{e.preventDefault();asked++;before?.();dlg.close();if(location.hash===hash){history.back();go()}else location.replace(hash)}
async function look(){
  const me=++asked,q=fq.value.trim();if(!q)return found.replaceChildren(hint())
  const[f,s]=await Promise.all([get('/d/find?q='+encodeURIComponent(q)),get('/api/v1/scenes/query',{filter:{all:[]},q,sort:'date',desc:true,offset:0,limit:6})]).catch(e=>{if(me===asked)found.replaceChildren(el('p',{class:'hint'},"Couldn't search: "+e.message));return[]});if(me!==asked||!f)return
  const only=(kind,t)=>()=>{S=blank();S.chips=[{kind,id:t.id,name:t.name,not:false}]},part=(t,k,cls,more)=>k.length&&el('section',{},el('h4',{},t,more),el('div',{class:cls},k)),also=x=>x.also&&el('small',{},'also '+x.also)
  const k=[part('Performers',f.performers.map(p=>el('a',{class:'fp',href:'#/performer/'+p.id,onclick:to('#/performer/'+p.id)},photo(p,'90px'),el('span',{},p.name,also(p)||el('small',{},num(p.scenes)+' scenes')))),'fps'),
    part('Tags',f.tags.map(t=>el('button',{class:'ft',onclick:to('#/scenes',only('tags',t))},t.name,also(t),el('i',{},num(t.scenes)))),'fts'),
    part('Studios',f.studio.map(t=>el('button',{class:'ft',onclick:to('#/scenes',only('studio',t))},t.name,also(t),el('i',{},num(t.scenes)))),'fts'),
    part('Scenes',s.items.map(x=>el('a',{class:'fs',href:'#/scene/'+x.id,onclick:to('#/scene/'+x.id)},el('span',{class:'pic'},img('/d/cover/'+x.id,'150px')),el('span',{},el('b',{},x.title||'Untitled'),el('small',{},[x.performers.slice(0,3).map(p=>p.name).join(', '),x.studio?.name].filter(Boolean).join(' · '))))),'fss',s.total>6&&el('button',{class:'every',onclick:to('#/scenes',()=>{S=blank();S.q=q})},`All ${num(s.total)}`))].filter(Boolean)
  found.replaceChildren(...k.length?k:[el('p',{class:'hint'},`Nothing found for “${q}”.`)]);found.scrollTop=0
}
fq.oninput=()=>{clearTimeout(waiting);waiting=setTimeout(look,110)}
dlg.oncancel=e=>{e.preventDefault();closeFind()};dlg.onclick=e=>{if(e.target===dlg)closeFind()};$('#fx').onclick=closeFind;addEventListener('popstate',()=>{if(dlg.open){asked++;dlg.close()}})
dlg.onkeydown=e=>{const a=[...found.querySelectorAll('a,button')],i=a.indexOf(document.activeElement);if(e.key==='ArrowDown'){e.preventDefault();a[Math.min(a.length-1,i+1)]?.focus()}else if(e.key==='ArrowUp'){e.preventDefault();i<=0?fq.focus():a[i-1].focus()}else if(e.key==='Enter'&&document.activeElement===fq){e.preventDefault();found.querySelector('a,section>div button')?.click()}}
$('#all').onclick=$('#dsearch').onclick=openFind
addEventListener('keydown',e=>{if((e.ctrlKey||e.metaKey)&&e.key==='k'){e.preventDefault();openFind();return}if(dlg.open)return;if(e.key==='Escape')panel(false);if(e.key==='/'&&!/INPUT|SELECT/.test(document.activeElement.tagName)){e.preventDefault();qbox.focus()}})
addEventListener('hashchange',go);shown();go()
