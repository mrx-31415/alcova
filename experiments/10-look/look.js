'use strict'
{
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
const blank=()=>({q:'',chips:[],minutes:0,height:0,unplayed:false,sort:'date'}),pblank=()=>({q:'',from:'',to:'',cup:'',hair:'',country:'',fav:false,sort:'scenes'})
let S=blank(),P=pblank(),page='',people=null,run=0,watcher=null
const query=(v,extra)=>{const all=v.chips.map(c=>{const f={field:c.kind,op:'any',value:[c.id],children:true};return c.not?{not:f}:f});if(extra)all.push(extra);if(v.minutes)all.push({field:'duration',op:'gte',value:v.minutes*60});if(v.height)all.push({field:'height',op:'gte',value:v.height});if(v.unplayed)all.push({field:'play_count',op:'eq',value:0});return{filter:{all},q:v.q,sort:v.sort,desc:v.sort!=='title',seed:7}}

const img=(u,sizes)=>el('img',{srcset:[480,960,1440].map(w=>`${u}?w=${w} ${w}w`).join(),sizes,src:u+'?w=960',alt:'',loading:'lazy',decoding:'async'})
function sceneCard(s,born){
  const pic=el('span',{class:'pic'},img('/d/cover/'+s.id,'(max-width:760px) 94vw, 400px'),el('span',{class:'len'},(s.height>=2000?'4K  ':'')+time(s.duration)))
  if(s.has_preview&&matchMedia('(hover:hover)').matches){let t=0,v=null;pic.addEventListener('mouseenter',()=>t=setTimeout(()=>{v=el('video',{src:`/api/v1/scenes/${s.id}/preview`,loop:true,playsinline:true});v.muted=true;pic.append(v);v.play().catch(()=>{})},130));pic.addEventListener('mouseleave',()=>{clearTimeout(t);if(v){v.pause();v.removeAttribute('src');v.load();v.remove();v=null}})}
  const at=born&&s.date?age(born,s.date):null
  return el('article',{class:'card','data-id':s.id},
    el('a',{class:'cover',href:`http://${location.hostname}:8590/?scene=${s.id}`,'aria-label':s.title||'Untitled'},pic),
    el('div',{class:'text'},
      el('p',{class:'from'},s.studio&&el('button',{onclick:()=>pick('studio',s.studio)},s.studio.name),s.date&&el('time',{},day(s.date)),at!=null&&el('span',{class:'age'},`age ${at}`)),
      el('h3',{},s.title||'Untitled'),
      el('p',{class:'who'},s.performers.slice(0,4).map((p,i)=>[i?', ':'',el('a',{href:'#/performer/'+p.id},p.name)]).flat(),s.performers.length>4&&` +${s.performers.length-4}`)))
}
async function grid(box,q,born,onTotal){
  const me=++run;watcher?.disconnect();let off=0,total=1,busy=false,g=null
  const old=new Map([...box.querySelectorAll('.card')].map(c=>[c.dataset.id,c])),end=el('div',{class:'end'}),card=s=>old.get(String(s.id))||sceneCard(s,born)
  const more=async()=>{if(busy||off>=total||me!==run)return;busy=true
    try{const r=await get('/api/v1/scenes/query',{...q,offset:off,limit:60});if(me!==run)return
      const c=r.items.map(card)
      if(!g){await ready(c.slice(0,12));if(me!==run)return;g=el('div',{class:'grid'});g.append(...c);box.replaceChildren(g,end)}else g.append(...c)
      total=r.total;if(!off)onTotal(total);off+=r.items.length;if(!total)end.textContent='No scenes match. Remove a filter to see more.'
    }catch(e){if(me!==run)return;end.textContent="Couldn't load scenes: "+e.message;total=0;if(!g)box.replaceChildren(end)}
    busy=false;if(me===run&&off<total&&end.getBoundingClientRect().top<innerHeight+1200)more()}
  await more();if(me!==run)return
  watcher=new IntersectionObserver(e=>e[0].isIntersecting&&more(),{rootMargin:'1200px'});watcher.observe(end)
}
/** Waits for the first pictures so they appear together, but never long. */
const ready=cards=>Promise.race([new Promise(r=>setTimeout(r,250)),Promise.all(cards.filter(c=>!c.isConnected).map(c=>{const i=c.querySelector('img');if(!i)return;i.loading='eager';return i.decode().catch(()=>{})}))])
function pick(kind,t){if(page!=='scenes'){S=blank();S.chips=[{kind,...t}];location.hash='#/scenes'}else{if(!S.chips.some(c=>c.kind===kind&&c.id===t.id))S.chips.push({kind,id:t.id,name:t.name});scenes()}scrollTo(0,0)}
const select=(label,v,opts,set)=>el('label',{class:'sel'},el('span',{},label),(()=>{const s=el('select',{onchange:e=>set(e.target.value)},opts.map(([a,b])=>el('option',{value:a},b)));s.value=v;return s})())
const active=()=>page==='performers'?['from','to','cup','hair','country','fav'].filter(k=>P[k]).length:S.chips.length+!!S.minutes+!!S.height+!!S.unplayed
function badge(){const n=active();$('#count').hidden=!n;$('#count').textContent=n}

const frame=(name,title,sorts,sort)=>{if(main.dataset.frame!==name){main.dataset.frame=name;main.replaceChildren(el('div',{class:'head'},el('h1',{},title+' ',el('span',{class:'n'})),el('div',{class:'chips'}),select('Sort','',sorts,sort)),el('div',{class:'box'}));side.replaceChildren()}return{n:$('.head .n'),chips:$('.head .chips'),sort:$('.head select'),box:$('#main>.box')}}
function scenes(){
  badge();const f=frame('scenes','Scenes',[['date','Release date'],['created_at','Newest added'],['rating','Rating'],['duration','Length'],['title','Title'],['random','Shuffled']],v=>{S.sort=v;scenes()})
  f.sort.value=S.sort;f.chips.replaceChildren(...S.chips.map(c=>el('span',{class:'chip'+(c.not?' not':'')},el('button',{title:c.not?'Include again':'Exclude instead',onclick:()=>{c.not=!c.not;scenes()}},(c.not?'Not ':'')+c.name),el('button',{'aria-label':'Remove '+c.name,onclick:()=>{S.chips=S.chips.filter(x=>x!==c);scenes()}},icon('close')))))
  grid(f.box,query(S),null,t=>f.n.textContent=num(t));filters()
}
let fid=0
async function filters(){
  const me=++fid,seg=(k,o)=>el('div',{class:'seg'},o.map(([v,t])=>el('button',{'aria-pressed':String(S[k]===v),onclick:()=>{S[k]=v;scenes()}},t)))
  const lists=el('div',{class:'lists'}),keep=side.querySelector('.lists')
  side.replaceChildren(top('Filter'),el('section',{},el('h4',{},'Length'),seg('minutes',[[0,'Any'],[10,'10+'],[30,'30+'],[60,'60+ min']])),el('section',{},el('h4',{},'Quality'),seg('height',[[0,'Any'],[720,'720p+'],[1080,'1080p+'],[2000,'4K']])),el('section',{},el('label',{class:'tick'},(()=>{const i=el('input',{type:'checkbox',onchange:e=>{S.unplayed=e.target.checked;scenes()}});i.checked=S.unplayed;return i})(),'Not watched yet')),lists)
  if(keep)lists.replaceWith(keep)
  const f=await get('/api/v1/scenes/facets',{...query(S),limit:400});if(me!==fid)return
  const list=(kind,name)=>{const ul=el('ul'),all=(f[kind]||[]).filter(x=>!x.name.startsWith('[')&&!S.chips.some(c=>c.kind===kind&&c.id===x.id));const draw=t=>ul.replaceChildren(...all.filter(x=>x.name.toLowerCase().includes(t)).slice(0,t?20:8).map(x=>el('li',{},el('button',{onclick:()=>pick(kind,x)},el('span',{},x.name),el('i',{},num(x.count))))));draw('');return el('section',{},el('h4',{},name),el('input',{type:'search',placeholder:'Find '+name.toLowerCase(),'aria-label':'Find '+name.toLowerCase(),oninput:e=>draw(e.target.value.trim().toLowerCase())}),ul)}
  side.querySelector('.lists')?.replaceWith(el('div',{class:'lists'},list('tags','Tags'),list('performers','Performers'),list('studio','Studios')))
}
const top=t=>el('div',{class:'top'},el('h2',{},t),el('button',{onclick:()=>{if(page==='performers'){P=pblank();performers()}else{S=blank();qbox.value='';scenes()}}},'Clear'),el('button',{class:'x','aria-label':'Close',onclick:()=>panel(false)},icon('close')))

async function performers(){
  badge();const me=++run;people||=await get('/d/performers');if(me!==run)return
  const now=people.map(p=>({...p,age:p.death_date?age(p.birthdate,p.death_date):age(p.birthdate)})),t=P.q.toLowerCase()
  const a=now.filter(p=>(!t||p.name.toLowerCase().includes(t))&&(!P.from||p.age>=+P.from&&p.age!=null)&&(!P.to||p.age<=+P.to&&p.age!=null)&&(!P.cup||p.cup===P.cup)&&(!P.hair||(p.hair||'').toLowerCase()===P.hair)&&(!P.country||p.country===P.country)&&(!P.fav||p.favorite))
  const last=(x,y,k,d)=>(x[k]==null)-(y[k]==null)||d*(x[k]-y[k]);a.sort((x,y)=>(P.sort==='name'?0:P.sort==='young'?last(x,y,'age',1):P.sort==='old'?last(x,y,'age',-1):last(x,y,P.sort,-1))||x.name.localeCompare(y.name))
  const f=frame('performers','Performers',[['scenes','Most scenes'],['name','Name'],['rating','Rating'],['young','Youngest'],['old','Oldest'],['height','Tallest']],v=>{P.sort=v;performers()});f.sort.value=P.sort;f.n.textContent=num(a.length)
  const old=new Map([...f.box.querySelectorAll('.person')].map(c=>[c.dataset.id,c])),g=el('div',{class:'people'}),end=el('div',{class:'end'},a.length?'':'No performers match. Remove a filter to see more.');let off=0
  const more=()=>{g.append(...a.slice(off,off+60).map(p=>old.get(String(p.id))||personCard(p)));off+=60;if(off<a.length&&end.getBoundingClientRect().top<innerHeight+1200)more()}
  watcher?.disconnect();const first=a.slice(0,60).map(p=>old.get(String(p.id))||personCard(p));off=60;if(old.size){await ready(first.slice(0,21));if(me!==run)return}g.append(...first);f.box.replaceChildren(g,end);watcher=new IntersectionObserver(e=>e[0].isIntersecting&&off<a.length&&more(),{rootMargin:'1200px'});watcher.observe(end)
  const opts=(k,f=x=>x)=>{const m=new Map();for(const p of people){const v=k==='hair'?(p.hair||'').toLowerCase():p[k];if(v)m.set(v,(m.get(v)||0)+1)}return[['','Any'],...[...m].sort((x,y)=>k==='cup'?x[0].length-y[0].length||x[0].localeCompare(y[0]):y[1]-x[1]).map(([v,n])=>[v,`${f(v)} (${num(n)})`])]}
  const set=k=>v=>{P[k]=v;performers()},years=(k,l)=>el('input',{type:'number',min:18,max:99,inputmode:'numeric',placeholder:l,'aria-label':'Age '+l.toLowerCase(),value:P[k],onchange:e=>set(k)(e.target.value)})
  side.replaceChildren(top('Filter'),el('section',{},el('h4',{},'Age'),el('div',{class:'two'},years('from','From'),years('to','To'))),el('section',{class:'stack'},select('Cup',P.cup,opts('cup'),set('cup')),select('Hair',P.hair,opts('hair',x=>x[0].toUpperCase()+x.slice(1)),set('hair')),select('Country',P.country,opts('country',country),set('country'))),el('section',{},el('label',{class:'tick'},(()=>{const i=el('input',{type:'checkbox',onchange:e=>set('fav')(e.target.checked)});i.checked=P.fav;return i})(),'Favourites only')))
}
const photo=(p,w)=>el('span',{class:'photo'},p.pic?(()=>{const i=img('/d/pic/'+p.pic,w);i.onerror=()=>i.replaceWith(el('span',{class:'letter'},p.name[0]));return i})():el('span',{class:'letter'},p.name[0]))
const personCard=p=>el('a',{class:'person','data-id':p.id,href:'#/performer/'+p.id},photo(p,'(max-width:760px) 46vw, 220px'),el('span',{class:'name'},p.name),el('span',{class:'sub'},[p.age!=null&&(p.death_date?`died at ${p.age}`:String(p.age)),`${num(p.scenes)} scenes`].filter(Boolean).join(' · ')),p.rating&&stars(p.rating))

async function performer(id){
  const me=++run;watcher?.disconnect();const p=await get('/d/performer/'+id);if(me!==run)return;main.dataset.frame='performer'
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
      el('div',{class:'groups'},facts('About',[['Born',day(p.birthdate)],['Died',day(p.death_date)],['Country',p.country&&country(p.country)],['Ethnicity',p.ethnicity],['Active',years[0]&&`${years[0]} to ${years[1]||'now'}`]]),facts('Looks',[['Hair',p.hair_color],['Eyes',p.eye_color],['Height',p.height&&`${p.height} cm`],['Weight',p.weight&&`${p.weight} kg`],['Breasts',p.fake_tits],['Tattoos',p.tattoos],['Piercings',p.piercings]])),
      p.details&&el('p',{class:'bio'},p.details),
      links.length>0&&el('p',{class:'links'},links.slice(0,6).map(([h,u])=>el('a',{href:u,target:'_blank',rel:'noreferrer noopener'},h)),links.length>6&&el('span',{},`+${links.length-6}`)))),
    el('div',{class:'head'},el('h2',{},'Scenes ',n),el('div',{class:'chips'})),box)
  grid(box,query({...blank(),sort:'date'},{field:'performers',op:'any',value:[id]}),p.birthdate,t=>n.textContent=num(t))
}
function panel(on){root.classList.toggle('open',on);$('#filter').setAttribute('aria-expanded',String(on));if(on)side.querySelector('.x')?.focus({preventScroll:true})}
const where={}
function go(){
  const[,p,id]=location.hash.split('/');where[page]=scrollY;page=p==='performers'?'performers':p==='performer'?'performer':'scenes'
  root.dataset.page=page;panel(false);document.querySelectorAll('[data-page]').forEach(a=>a!==root&&a.toggleAttribute('aria-current',page.startsWith(a.dataset.page.slice(0,-1))))
  qbox.value=page==='performers'?P.q:page==='scenes'?S.q:'';qbox.placeholder=page==='performers'?'Search performers':'Search scenes';scrollTo(0,0)
  Promise.resolve(page==='performers'?performers():page==='performer'?performer(+id):scenes()).catch(e=>main.replaceChildren(el('p',{class:'end'},"Couldn't load this page: "+e.message)))
}
let typing=0;qbox.addEventListener('input',()=>{clearTimeout(typing);typing=setTimeout(()=>{const v=qbox.value.trim();if(page==='performers'){P.q=v;performers()}else{S.q=v;if(page==='scenes')scenes();else location.hash='#/scenes'}},160)})
const shown=()=>$('#mode').textContent=root.dataset.mode==='dark'?'Light':'Dark'
$('#mode').onclick=()=>{localStorage.mode=root.dataset.mode=root.dataset.mode==='dark'?'light':'dark';shown()}
$('#filter').onclick=$('#dfilter').onclick=()=>panel(!root.classList.contains('open'));$('#veil').onclick=()=>panel(false);$('#dsearch').onclick=()=>{panel(false);scrollTo(0,0);qbox.focus()}
addEventListener('keydown',e=>{if(e.key==='Escape')panel(false);if(e.key==='/'&&!/INPUT|SELECT/.test(document.activeElement.tagName)){e.preventDefault();qbox.focus()}})
addEventListener('hashchange',go);shown();go()
}
