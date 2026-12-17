import {play} from '/stream.js'
import {player} from '/player.js'
import {settingsPage} from '/settings.js'
import {metadata} from '/edit.js'
const root=document.documentElement,$=s=>document.querySelector(s),side=$('#side'),main=$('#main'),qbox=$('#q')
const el=(t,p={},...k)=>{const e=document.createElement(t);for(const[a,v]of Object.entries(p)){if(v==null||v===false)continue;if(a.startsWith('on'))e.addEventListener(a.slice(2),v);else if(a==='class')e.className=v;else e.setAttribute(a,v===true?'':v)}e.append(...k.flat().filter(x=>x!=null&&x!==false));return e}
const icon=n=>{const s=document.createElementNS('http://www.w3.org/2000/svg','svg'),u=document.createElementNS('http://www.w3.org/2000/svg','use');u.setAttribute('href','#i-'+n);s.append(u);return s}
const get=async(u,b)=>{const r=await fetch(u,b?{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(b)}:{});if(!r.ok)throw new Error(r.status+' '+await r.text());return r.json()}
let titled='Alcova';const sfwOn=()=>root.hasAttribute('data-sfw'),name=()=>document.title=sfwOn()?'Alcova':titled
const num=n=>n.toLocaleString('en'),time=s=>{if(s==null)return'';s=Math.round(s);const h=s/3600|0,m=(s/60|0)%60,x=String(s%60).padStart(2,'0');return h?`${h}:${String(m).padStart(2,'0')}:${x}`:`${m}:${x}`}
const MON='Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split(' '),day=d=>{if(!d)return'';const[y,m,x]=d.slice(0,10).split('-');return[x&&+x,m&&MON[m-1],y].filter(Boolean).join(' ')}
const age=(b,at)=>{if(!b)return null;const[y,m=1,d=1]=b.slice(0,10).split('-').map(Number),n=at?at.slice(0,10).split('-').map(Number):[new Date().getFullYear(),new Date().getMonth()+1,new Date().getDate()];return n[0]-y-((n[1]||1)<m||((n[1]||1)===m&&(n[2]||1)<d)?1:0)}
const land=new Intl.DisplayNames(['en'],{type:'region'}),country=c=>{try{return/^[A-Z]{2}$/.test(c)?land.of(c):c}catch{return c}}
const stars=r=>r?el('span',{class:'stars','aria-label':`Rated ${(r/20).toFixed(1)} of 5`},'★ '+(r/20).toFixed(1)):null

// What is shown. A filter is one or more sets; a result has to fit one of them completely.
const set0=()=>({chips:[],any:{},r:{},height:0,unplayed:false,fav:false}),fresh=sort=>()=>({q:'',sort,sets:[set0()],cur:0}),blank=fresh('date'),pblank=fresh('scenes'),kblank=fresh('added')
let S=blank(),P=pblank(),K=kblank(),G={q:'',group:'',sort:'scenes'},Z={q:''},page='',people=null,run=0,serial=0,again=null,leave=null,watcher=null,detail=null
const state=()=>({performers:P,moments:K,tags:G,settings:Z,new:Z})[page]||S,cur=()=>{const v=state();return v.sets[v.cur]},draws=()=>({performers,moments,tags,settings,new:()=>meta.newPage()})[page]||scenes
function refresh(){const v=state();if(v.sets?.length>1){const c=v.sets[v.cur];v.sets=v.sets.filter(s=>s===c||parts(s).length);v.cur=v.sets.indexOf(c)}draws()()}
// A scene has one studio and a person one hair colour, so several of those always mean "any of these".
const ONE=new Set(['studio','cup','hair','country','tall','breasts','type','butt','shape','missing']),anyOf=(s,kind)=>ONE.has(kind)||kind.startsWith('w.')||!!s.any[kind],ins=(s,kind)=>s.chips.filter(c=>c.kind===kind&&!c.not),outs=(s,kind)=>s.chips.filter(c=>c.kind===kind&&c.not)
const RANGE={age:['Age',''],cm:['Height',' cm'],n:['Scenes',''],stars:['Rating',''],min:['Length',' min'],year:['Year',''],wage:['Performer’s age',''],wcm:['Performer’s height',' cm'],cup:['Cup',''],wcup:['Performer’s cup',''],hips:['Hips','″'],whips:['Performer’s hips','″']}
// Cup steps as the server counts them. Sizes that hold the same share a step.
const CUPS=['AA','A','B','C','D','DD / E','DDD / F','G','H','I','J','K','L','M'],said=(k,v)=>v&&/cup$/.test(k)?CUPS[v]:v
/** Everything chosen in a set, as text with a way to take it away. */
function parts(s){
  const out=s.chips.map(c=>({text:(c.kind.startsWith('w.')?'Performer: ':c.kind==='missing'?'Missing: ':'')+c.name,not:c.not,flip:()=>c.not=!c.not,drop:()=>s.chips=s.chips.filter(x=>x!==c)}))
  for(const[k,[name,unit]]of Object.entries(RANGE)){const[a,b]=(s.r[k]||[]).map(v=>said(k,v));if(a||b)out.push({text:a&&b?`${name} ${a} to ${b}${unit}`:a?`${name} ${a}${unit} or more`:`${name} up to ${b}${unit}`,drop:()=>delete s.r[k]})}
  if(s.height)out.push({text:s.height>=2000?'4K':`${s.height}p or better`,drop:()=>s.height=0});if(s.unplayed)out.push({text:'Not watched yet',drop:()=>s.unplayed=false});if(s.fav)out.push({text:'Favourites',drop:()=>s.fav=false});return out
}
function node(s,without){
  const all=[],f=(kind,value)=>({field:kind,op:'any',value,children:true}),num=(field,op,value)=>all.push({field,op,value}),r=k=>s.r[k]||['','']
  for(const kind of['tags','performers','studio']){const a=ins(s,kind).map(c=>c.id);if(a.length&&kind!==without)anyOf(s,kind)?all.push(f(kind,a)):a.forEach(i=>all.push(f(kind,[i])));outs(s,kind).forEach(c=>all.push({not:f(kind,[c.id])}))}
  const[m1,m2]=r('min'),[y1,y2]=r('year');if(m1)num('duration','gte',m1*60);if(m2)num('duration','lt',m2*60+60);if(y1)num('date','gte',String(y1));if(y2)num('date','lt',String(+y2+1));if(s.height)num('height','gte',s.height);if(s.unplayed)num('play_count','eq',0)
  const lack=c=>({field:LACK[c.id],op:'is_null'});if(ins(s,'missing').length)all.push({any:ins(s,'missing').map(lack)});outs(s,'missing').forEach(c=>all.push({not:lack(c)}))
  // One and the same performer has to fit all of this.
  const w={},part=(k,l)=>{for(const c of l)((w[k]||={})[c.kind.slice(2)]||=[]).push(c.id)};part('in',s.chips.filter(c=>c.kind.startsWith('w.')&&!c.not));part('out',s.chips.filter(c=>c.kind.startsWith('w.')&&c.not));if(r('wage').some(Boolean))w.age=r('wage');for(const k of['cm','cup','hips'])if(r('w'+k).some(Boolean))w[k]=r('w'+k);if(Object.keys(w).length)all.push({performer:w})
  return{all}
}
const query=(v,extra)=>{const sets=v.sets.filter(s=>parts(s).length).map(s=>node(s)),all=extra?[extra]:[];if(sets.length)all.push({any:sets});return{filter:{all},q:v.q,sort:v.sort,desc:v.sort!=='title',seed:7}}

const img=(u,sizes)=>el('img',{srcset:[480,960,1440].map(w=>`${u}?w=${w} ${w}w`).join(),sizes,src:u+'?w=960',alt:'',loading:'lazy',decoding:'async'})
function sceneCard(s,born){
  const pic=el('span',{class:'pic'},img('/d/cover/'+s.id,'(max-width:760px) 94vw, 400px'),el('span',{class:'len'},(s.height>=2000?'4K  ':'')+time(s.duration)))
  if(s.has_preview&&matchMedia('(hover:hover)').matches){let t=0,v=null;pic.addEventListener('mouseenter',()=>t=setTimeout(()=>{if(sfwOn())return;v=el('video',{src:`/api/v1/scenes/${s.id}/preview`,loop:true,playsinline:true});v.muted=true;pic.append(v);v.play().catch(()=>{})},130));pic.addEventListener('mouseleave',()=>{clearTimeout(t);if(v){v.pause();v.removeAttribute('src');v.load();v.remove();v=null}})}
  const at=born&&s.date?age(born,s.date):null
  return el('article',{class:'card','data-id':s.id},
    el('a',{class:'cover',href:'#/scene/'+s.id,'aria-label':s.title||'Untitled'},pic),
    el('div',{class:'text'},
      el('p',{class:'from'},s.studio&&el('button',{onclick:()=>pick('studio',s.studio)},s.studio.name),s.date&&el('time',{},day(s.date)),at!=null&&el('span',{class:'age'},`age ${at}`)),
      el('h3',{},s.title||'Untitled'),
      el('p',{class:'who'},s.performers.slice(0,4).map((p,i)=>[i?', ':'',el('a',{href:'#/performer/'+p.id},p.name)]).flat(),s.performers.length>4&&` +${s.performers.length-4}`)))
}
async function grid(box,ask,make,onTotal){
  const me=run=++serial;watcher?.disconnect();let off=0,total=1,busy=false,g=null
  const old=new Map([...box.querySelectorAll('.card')].map(c=>[c.dataset.id,c])),end=el('div',{class:'end'}),card=s=>old.get(String(s.id))||make(s)
  const more=async()=>{if(busy||off>=total||me!==run)return;busy=true
    try{const r=await ask({offset:off,limit:60});if(me!==run)return
      const c=r.items.map(card)
      if(!g){await ready(c.slice(0,12));if(me!==run)return;g=el('div',{class:'grid'});g.append(...c);box.replaceChildren(g,end)}else g.append(...c)
      total=r.total;if(!off)onTotal(total);off+=r.items.length;if(!total)end.textContent='Nothing matches. Remove a filter to see more.'
    }catch(e){if(me!==run)return;end.textContent="Couldn't load this: "+e.message;total=0;if(!g)box.replaceChildren(end)}
    finally{busy=false}if(me===run&&off<total&&end.getBoundingClientRect().top<innerHeight+1200)more()}
  await more();if(me!==run)return
  again=()=>{run=me;watcher=new IntersectionObserver(e=>e[0].isIntersecting&&more(),{rootMargin:'1200px'});watcher.observe(end)};again()
}
const sceneAsk=q=>p=>get('/api/v1/scenes/query',{...q,...p})
/** Waits for the first pictures so they appear together, but never long. */
const ready=cards=>Promise.race([new Promise(r=>setTimeout(r,250)),Promise.all(cards.filter(c=>!c.isConnected).map(c=>{const i=c.querySelector('img');if(!i)return;i.loading='eager';return i.decode().catch(()=>{})}))])
/** Includes or excludes something; asking for what it already is takes it away. */
function choose(kind,t,not){const s=cur(),c=s.chips.find(c=>c.kind===kind&&c.id===t.id);if(!c)s.chips.push({kind,id:t.id,name:t.name,not});else if(!!c.not===not)s.chips=s.chips.filter(x=>x!==c);else c.not=not;refresh()}
const only=(kind,t)=>{S=blank();S.sets[0].chips=[{kind,id:t.id,name:t.name,not:false}]}
function pick(kind,t){if(page!=='scenes'){only(kind,t);location.hash='#/scenes'}else{const s=cur();s.chips=s.chips.filter(c=>c.kind!==kind||c.id!==t.id);choose(kind,t,false);scrollTo(0,0)}}
/** One list of things to include or exclude. What is chosen stays at the top. */
const typed={}
function chooser(kind,name,items,extra){
  const s=cur(),key=page+kind,chosen=s.chips.filter(c=>c.kind===kind),count=new Map(items.filter(x=>x.count!=null).map(x=>[x.id,x.count])),ul=el('ul')
  const row=(x,c)=>el('li',{class:c?(c.not?'out':'in'):null},el('button',{class:'yes','data-key':kind+x.id,'aria-pressed':String(!!c&&!c.not),title:'Include',onclick:()=>choose(kind,x,false)},el('span',{class:'mark'},c&&!c.not&&icon('check')),el('span',{class:'what'},x.name),!c?.not&&count.has(x.id)&&el('i',{},num(count.get(x.id)))),el('button',{class:'no','aria-pressed':String(!!c?.not),'aria-label':'Exclude '+x.name,title:'Exclude',onclick:()=>choose(kind,x,true)},icon('minus')))
  const draw=()=>{const t=(typed[key]||'').toLowerCase(),rest=items.filter(x=>!chosen.some(c=>c.id===x.id)&&x.name.toLowerCase().includes(t));ul.replaceChildren(...chosen.map(c=>row(c,c)),...rest.slice(0,t?20:7).map(x=>row(x)));if(t&&!rest.length)ul.append(el('li',{class:'none'},'Nothing found'))}
  const box=el('section',{},el('h4',{},name));if(extra)box.append(extra);if(!anyOf({any:{}},kind)&&ins(s,kind).length>1)box.append(el('div',{class:'seg small'},[[false,'All of these'],[true,'Any of these']].map(([a,t])=>el('button',{'aria-pressed':String(!!s.any[kind]===a),onclick:()=>{s.any[kind]=a;refresh()}},t))))
  if(items.length>7||typed[key]){const i=el('input',{type:'search','data-key':'find'+kind,placeholder:'Find '+name.toLowerCase(),'aria-label':'Find '+name.toLowerCase(),oninput:e=>{typed[key]=e.target.value.trim();draw()}});i.value=typed[key]||'';box.append(i)}
  draw();box.append(ul);return box
}
/** From and to, either of which may be left out. */
function range(k,min,max,step=1){const s=cur(),one=(i,l)=>el('input',{type:'number','data-key':k+i,min,max,step,inputmode:step<1?'decimal':'numeric',placeholder:l,'aria-label':`${RANGE[k][0]} ${l.toLowerCase()}`,value:s.r[k]?.[i]??'',onchange:e=>{const r=[...(s.r[k]||['',''])];r[i]=e.target.value;s.r[k]=r;refresh()}});return el('div',{class:'two'},one(0,'From'),one(1,'To'))}
const ranged=(k,min,max,step)=>el('section',{},el('h4',{},RANGE[k][0]+(RANGE[k][1]&&`, ${RANGE[k][1].trim()}`)),range(k,min,max,step))
const cups=k=>{const s=cur(),one=(i,l)=>{const e=el('select',{'data-key':k+i,'aria-label':`${RANGE[k][0]} ${l.toLowerCase()}`,onchange:e=>{const r=[...(s.r[k]||['',''])];r[i]=e.target.value;s.r[k]=r;refresh()}},el('option',{value:''},l),CUPS.map((c,n)=>el('option',{value:n},c)));e.value=s.r[k]?.[i]??'';return e};return el('div',{class:'two'},one(0,'From'),one(1,'To'))}
/** Changes the panel without losing the place or the focus in it. */
function fill(...k){const y=side.scrollTop,a=document.activeElement,key=side.contains(a)&&a.dataset.key,at=key&&a.type==='search'&&a.selectionStart;side.replaceChildren(...k.filter(Boolean));side.scrollTop=y;if(key){const e=[...side.querySelectorAll('[data-key]')].find(e=>e.dataset.key===key);e?.focus({preventScroll:true});if(e&&Number.isInteger(at))e.setSelectionRange(at,at)}}
const tick=(t,k)=>{const s=cur();return el('section',{},el('label',{class:'tick'},(()=>{const i=el('input',{type:'checkbox',onchange:e=>{s[k]=e.target.checked;refresh()}});i.checked=s[k];return i})(),t))}
const chips=s=>parts(s).map(p=>el('span',{class:'chip'+(p.not?' not':'')},p.flip?el('button',{title:p.not?'Include instead':'Exclude instead',onclick:()=>{p.flip();refresh()}},(p.not?'Not ':'')+p.text):el('span',{class:'fixed'},p.text),el('button',{'aria-label':'Remove '+p.text,onclick:()=>{p.drop();refresh()}},icon('close'))))
const allChips=v=>v.sets.filter(s=>parts(s).length).flatMap((s,i)=>[i?el('span',{class:'or'},'or'):null,...chips(s)]).filter(Boolean)
const select=(label,v,opts,set)=>el('label',{class:'sel'},el('span',{},label),icon('sort'),(()=>{const s=el('select',{onchange:e=>set(e.target.value)},opts.map(([a,b])=>el('option',{value:a},b)));s.value=v;return s})())
function badge(){const n=state().sets?.reduce((n,s)=>n+parts(s).length,0)||0;$('#count').hidden=!n;$('#count').textContent=n;const d=$('#dcount');d.hidden=!n;d.textContent=n}
let found1=null;const counted=f=>n=>{f.n.textContent=num(n);found1=n;const e=side.querySelector('.top .n');if(e)e.textContent=num(n)}
/** The head of the panel: what is chosen, and other sets after "or". It stays in view. */
function top(){
  const v=state(),some=v.sets.some(s=>parts(s).length),many=v.sets.length>1
  return el('div',{class:'top'},el('div',{class:'bar'},el('h2',{},'Filter ',el('span',{class:'n'},found1==null?'':num(found1))),some&&el('button',{onclick:()=>{for(const k in typed)delete typed[k];v.sets=[set0()];v.cur=0;refresh()}},'Clear'),el('button',{class:'x','aria-label':'Close',onclick:()=>panel(false)},icon('close'))),
    (some||many)&&el('div',{class:'picked'},v.sets.map((s,i)=>el('div',{class:'set'+(many&&i===v.cur?' on':'')},many&&el('button',{class:'which','aria-pressed':String(i===v.cur),onclick:()=>{v.cur=i;refresh()}},i?'or':'Either',i!==v.cur&&el('small',{},'Edit')),el('div',{class:'chips'},parts(s).length?chips(s):el('small',{},'Choose filters below')))),
      parts(v.sets[v.cur]).length>0&&el('button',{class:'addor',onclick:()=>{v.sets.push(set0());v.cur=v.sets.length-1;refresh()}},'Or something else…')))
}

const frame=(name,title,sorts,v)=>{if(main.dataset.frame!==name){main.dataset.frame=name;found1=null;main.replaceChildren(el('div',{class:'head'},el('h1',{},title+' ',el('span',{class:'n'})),el('div',{class:'chips'}),select('Sort','',sorts,x=>{state().sort=x;refresh()})),el('div',{class:'box'}));side.replaceChildren()}const f={n:$('.head .n'),chips:$('.head .chips'),sort:$('.head select'),box:$('#main>.box')};f.sort.value=v.sort;if(v.sets)f.chips.replaceChildren(...allChips(v));badge();return f}
/** Buttons beside the title of a page. */
function heads(f,kind){if($('.headb'))return;const b=(i,t,label,onclick)=>el('button',{class:'headb',title:label,'aria-label':label,onclick},icon(i),el('span',{},t));f.sort.closest('.sel').before(...[kind==='performer'&&b('plus','Add','Add performer',()=>meta.addPerformer()),b('check','Select','Select several',()=>root.hasAttribute('data-choosing')?meta.stop():meta.bulk(kind))].filter(Boolean))}
/** Offers to look up everything that lacks something. */
function strip(kind,n){const old=$('#main>.strip');if(!state().sets.some(s=>ins(s,'missing').length)||!n)return old?.remove();const s=old||el('div',{class:'strip'});s.replaceChildren(el('span',{},'Fills in only what is missing. Unclear ones wait for you.'),el('button',{class:'do main',onclick:()=>meta.findAll(kind,n)},`Look up ${n===1?'this one':`all ${num(n)}`}`));if(!old)$('#main>.box').before(s)}
const LACK={Studio:'studio',Performers:'performers',Tags:'tags',Date:'date'}
function scenes(){
  const f=frame('scenes','Scenes',[['date','Release date'],['created_at','Newest added'],['rating','Rating'],['duration','Length'],['title','Title'],['random','Shuffled']],S)
  heads(f,'scene');grid(f.box,sceneAsk(query(S)),s=>sceneCard(s),n=>{counted(f)(n);strip('scene',n)});lists()
}
// Clips of moments. Those in view play by themselves, four loading at a time; the picture stays until a clip moves.
const calm=matchMedia('(prefers-reduced-motion:reduce)').matches||navigator.connection?.saveData,playing=()=>!sfwOn()&&(localStorage.clips??(calm?'off':'on'))==='on',clips=new Map();let loading=0
function nextClip(){for(const[pic,c]of clips){if(loading>=4)return;if(c.v||!c.due)continue
  const v=c.v=el('video',{class:'clip',loop:true,playsinline:true});v.muted=true;loading++;c.busy=true;const done=()=>{if(c.busy){c.busy=false;loading--;nextClip()}};c.done=done
  v.addEventListener('playing',()=>{v.classList.add('on');done()},{once:true});v.addEventListener('error',()=>{v.remove();done()},{once:true});v.src=pic.dataset.clip;pic.querySelector('.len').before(v);v.play().catch(()=>{})}}
function startClip(pic,wait){if(clips.has(pic))return;const c={due:false};clips.set(pic,c);c.t=setTimeout(()=>{c.due=true;nextClip()},wait)}
function stopClip(pic){const c=clips.get(pic);if(!c)return;clips.delete(pic);clearTimeout(c.t);if(c.v){c.v.pause();c.v.remove();c.v.removeAttribute('src');c.v.load();c.done()}}
const inView=new IntersectionObserver(es=>{for(const e of es)e.isIntersecting&&playing()?startClip(e.target,250):stopClip(e.target)},{threshold:.5})
/** Lets a picture play its moment: by itself when in view, or only under the mouse. */
function moving(pic,u,self){pic.dataset.clip='/d/clip/'+u;if(self)inView.observe(pic);if(matchMedia('(hover:hover)').matches){pic.addEventListener('mouseenter',()=>(self&&playing())||sfwOn()||startClip(pic,130));pic.addEventListener('mouseleave',()=>(self&&playing())||stopClip(pic))}return pic}
function playSwitch(){const b=el('button',{class:'plays',onclick:()=>{if(sfwOn())return;localStorage.clips=playing()?'off':'on';draw();lookAgain()}}),draw=()=>{b.setAttribute('aria-label','Play previews');b.setAttribute('aria-pressed',String(playing()));b.title=playing()?'Show pictures only':'Play the moments in view';b.replaceChildren(icon(playing()?'pause':'play'),el('span',{},'Previews'))};b.draw=draw;draw();return b}
/** Starts or stops the clips in view after a change of mind. */
const lookAgain=()=>main.querySelectorAll('.mark1 .pic').forEach(p=>{stopClip(p);inView.unobserve(p);inView.observe(p)})
function moments(){
  const f=frame('moments','Moments',[['added','Newest added'],['date','Release date'],['title','Name'],['random','Shuffled']],K);if(!$('.plays'))f.sort.closest('.sel').before(playSwitch())
  grid(f.box,p=>get('/d/markers',{...query(K),...p}),markerCard,counted(f));lists()
}
const markerCard=m=>{const u=`${m.scene}/${Math.floor(m.t)}`,i=el('img',{src:'/d/moment/'+u,alt:'',loading:'lazy',decoding:'async'}),pic=el('span',{class:'pic'},i,el('span',{class:'len'},time(m.t)));i.onerror=()=>i.remove();pic.style.backgroundImage=`url(/d/frame/${u})`;moving(pic,u,true)
  return el('article',{class:'card mark1','data-id':m.id},el('a',{class:'cover',href:'#/scene/'+u,'aria-label':m.title},pic),el('div',{class:'text'},el('h3',{},m.title),el('p',{class:'who'},m.performers.map((p,i)=>[i?', ':'',el('a',{href:'#/performer/'+p.id},p.name)]).flat()),el('p',{class:'from'},el('span',{},m.in||'Untitled'))))}
// The lists of the panel for scenes and markers, with counts from the server.
let fid=0;const LISTS={}
async function lists(){
  const me=++fid,here=page,F=LISTS[here]||={tags:[],performers:[],studio:[]},s=cur(),v=state()
  const seg=(k,o)=>el('div',{class:'seg'},o.map(([x,t])=>el('button',{'data-key':k+x,'aria-pressed':String(s[k]===x),onclick:()=>{s[k]=x;refresh()}},t)))
  const who=()=>{const n=s.chips.some(c=>c.kind.startsWith('w.'))||['wage','wcm','wcup','whips'].some(k=>s.r[k]),l=(k,name,o,extra)=>chooser('w.'+k,name,o.map(x=>({id:k==='hair'?x.toLowerCase():x,name:x})),extra),d=el('details',{class:'whobox',ontoggle:e=>lists.open=e.target.open},el('summary',{},'With a performer who is…'),el('p',{class:'hint2'},'One performer has to fit all of this.'),ranged('wage',18,99),ranged('wcm',120,220),l('type','Breasts are',['Natural','Fake']),l('breasts','Breast size',['Small','Medium','Large','Very large']),el('section',{},el('h4',{},'Cup'),cups('wcup')),l('butt','Butt',['Small','Medium','Large','Very large'],range('whips',20,60)),l('shape','Shape',['Hourglass','Top-heavy','Pear','Straight']),l('hair','Hair',['Blonde','Brunette','Black','Red','Auburn']));d.open=lists.open??!!n;return d}
  const draw=()=>fill(top(),chooser('tags','Tags',F.tags),chooser('performers','Performers',F.performers),here==='scenes'&&who(),chooser('studio','Studios',F.studio),...here==='scenes'?[ranged('min',0,600),ranged('year',1960,2100),el('section',{},el('h4',{},'Quality'),seg('height',[[0,'Any'],[720,'720p+'],[1080,'1080p+'],[2000,'4K']])),chooser('missing','Details missing',Object.keys(LACK).map(x=>({id:x,name:x}))),tick('Not watched yet','unplayed')]:[])
  draw()
  // Where "any of these" holds, more choices widen the result, so their counts leave out what is chosen there.
  const kinds=['tags','performers','studio'],wide=kinds.filter(k=>anyOf(s,k)&&ins(s,k).length),ask=w=>get(here==='moments'?'/d/markers':'/api/v1/scenes/facets',{filter:node(s,w),q:v.q,...here==='moments'?{facets:true}:{limit:5000}})
  const[f,...more]=await Promise.all([ask(),...wide.map(ask)]);if(me!==fid||page!==here)return
  wide.forEach((k,i)=>f[k]=more[i][k]);for(const k of kinds)F[k]=(f[k]||[]).filter(x=>!x.name.startsWith('['));draw()
}

async function performers(){
  const me=run=++serial;fid++;if(!people){const d=await get('/d/performers');people=d.people.map(p=>({...p,age:age(p.birthdate,p.death_date)}));people.names=d.tags;people.step=Object.fromEntries(people.map(p=>[p.cup,p.step]))}if(me!==run)return
  const cap=x=>x[0].toUpperCase()+x.slice(1),t=P.q.toLowerCase(),c=cur(),of={cup:p=>p.cup?[p.cup]:[],hair:p=>p.hair?[p.hair.toLowerCase()]:[],country:p=>p.country?[p.country]:[],tags:p=>p.tags,type:p=>p.type?[p.type]:[],tall:p=>p.body.height?[p.body.height]:[],missing:p=>[['Photo',p.pic],['Birth date',p.birthdate],['Height',p.height],['Measurements',p.measurements],['Country',p.country],['Hair',p.hair]].filter(x=>!x[1]).map(x=>x[0]),...Object.fromEntries(['breasts','butt','shape'].map(k=>[k,p=>p.body[k]?[p.body[k]]:[]]))},ORDER='Petite Small Average Medium Tall Large'.split(' ').concat('Very large')
  const val={age:p=>p.age,cm:p=>p.height,cup:p=>p.step,hips:p=>p.hips,n:p=>p.scenes,stars:p=>p.rating&&p.rating/20},named=p=>!t||p.name.toLowerCase().includes(t)
  const fits=(s,p,without)=>(!s.fav||p.favorite)&&Object.keys(val).every(k=>{const[a,b]=s.r[k]||[],x=val[k](p);return!a&&!b||x!=null&&(!a||x>=+a)&&(!b||x<=+b)})&&Object.keys(of).every(k=>{const has=of[k](p),a=ins(s,k);return!outs(s,k).some(c=>has.includes(c.id))&&(k===without||!a.length||(anyOf(s,k)?a.some(c=>has.includes(c.id)):a.every(c=>has.includes(c.id))))})
  const sets=P.sets.filter(s=>parts(s).length),last=(x,y,k,d)=>(x[k]==null)-(y[k]==null)||d*(x[k]-y[k]),a=people.filter(p=>named(p)&&(!sets.length||sets.some(s=>fits(s,p)))).sort((x,y)=>(P.sort==='name'?0:P.sort==='young'?last(x,y,'age',1):P.sort==='old'?last(x,y,'age',-1):last(x,y,P.sort,-1))||x.name.localeCompare(y.name))
  const f=frame('performers','Performers',[['scenes','Most scenes'],['name','Name'],['rating','Rating'],['young','Youngest'],['old','Oldest'],['height','Tallest']],P);counted(f)(a.length)
  const list=(k,name,extra)=>{const m=new Map();for(const p of people)if(named(p)&&fits(c,p,anyOf(c,k)&&k))for(const v of of[k](p))m.set(v,(m.get(v)||0)+1);return chooser(k,name,[...m].map(([id,count])=>({id,count,name:k==='tags'?people.names[id]:k==='country'?country(id):k==='hair'?cap(id):id})).filter(x=>x.name).sort((x,y)=>ORDER.includes(x.id)?ORDER.indexOf(x.id)-ORDER.indexOf(y.id):k==='cup'?(people.step[x.id]??99)-(people.step[y.id]??99)||x.id.localeCompare(y.id):y.count-x.count),extra)}
  fill(top(),ranged('age',18,99),list('tall','Height, cm',range('cm',120,220)),list('type','Breasts are'),list('breasts','Breast size'),list('cup','Cup',cups('cup')),list('shape','Shape'),list('butt','Butt, hips in inches',range('hips',20,60)),list('hair','Hair'),list('country','Countries'),ranged('stars',0,5,.1),ranged('n',0,9999),list('tags','Tags'),list('missing','Details missing'),tick('Favourites only','fav'))
  heads(f,'performer');strip('performer',a.length)
  const old=new Map([...f.box.querySelectorAll('.person')].map(c=>[c.dataset.id,c])),g=el('div',{class:'people'}),end=el('div',{class:'end'},a.length?'':'No performers match. Remove a filter to see more.'),card=p=>old.get(String(p.id))||personCard(p),first=a.slice(0,60).map(card);let off=60
  if(old.size){await ready(first.slice(0,21));if(me!==run)return}
  const more=()=>{g.append(...a.slice(off,off+60).map(card));off+=60;if(off<a.length&&end.getBoundingClientRect().top<innerHeight+1200)more()}
  g.append(...first);f.box.replaceChildren(g,end);watcher?.disconnect();again=()=>{run=me;watcher=new IntersectionObserver(e=>e[0].isIntersecting&&off<a.length&&more(),{rootMargin:'1200px'});watcher.observe(end)};again()
}
const photo=(p,w)=>el('span',{class:'photo'},p.pic?(()=>{const i=img('/d/pic/'+p.pic,w);i.onerror=()=>i.replaceWith(el('span',{class:'letter'},p.name[0]));return i})():el('span',{class:'letter'},p.name[0]))
const personCard=p=>el('a',{class:'person','data-id':p.id,href:'#/performer/'+p.id},photo(p,'(max-width:760px) 46vw, 220px'),el('span',{class:'name'},p.name),el('span',{class:'sub'},[p.age!=null&&(p.death_date?`died at ${p.age}`:String(p.age)),`${num(p.scenes)} scenes`].filter(Boolean).join(' · ')),p.rating&&stars(p.rating))

// Tags, by the outermost parent they belong to.
let tagList=null
async function tags(){
  const me=run=++serial;fid++;watcher?.disconnect();tagList||=await get('/d/tags');if(me!==run)return
  const f=frame('tags','Tags',[['scenes','Most scenes'],['markers','Most moments'],['name','Name']],G),t=G.q.toLowerCase(),by=(a,b)=>G.sort==='name'?a.name.localeCompare(b.name):b[G.sort]-a[G.sort]||a.name.localeCompare(b.name)
  const hit=tagList.filter(x=>!t||x.name.toLowerCase().includes(t)||x.also.some(a=>a.toLowerCase().includes(t))),groups=new Map();for(const x of hit){const g=x.group||'Other';groups.set(g,[...groups.get(g)||[],x])}
  const order=[...groups].sort((a,b)=>(a[0]==='Other')-(b[0]==='Other')||b[1].length-a[1].length);if(G.group&&!groups.has(G.group)&&!t)G.group='';f.n.textContent=num(hit.length)
  const tile=x=>{const a=t&&!x.name.toLowerCase().includes(t)&&x.also.find(a=>a.toLowerCase().includes(t));return el('div',{class:'tile'},el('button',{onclick:()=>pick('tags',x)},el('b',{},x.name),el('small',{},a?`also ${a}`:`${num(x.scenes)} scenes`)),x.markers>0&&el('button',{class:'mks',title:'Its moments','aria-label':`${x.markers} moments with ${x.name}`,onclick:()=>{K=kblank();K.sets[0].chips=[{kind:'tags',id:x.id,name:x.name,not:false}];location.hash='#/moments'}},icon('marker'),num(x.markers)))}
  const go1=g=>()=>{G.group=g;tags();scrollTo(0,0)},bar=el('div',{class:'gbar'},[['',hit.length],...order.map(([g,l])=>[g,l.length])].map(([g,n])=>el('button',{'aria-pressed':String(G.group===g),onclick:go1(g)},g||'All',el('i',{},num(n))))),x0=f.box.querySelector('.gbar')?.scrollLeft||0
  const show=G.group?order.filter(([g])=>g===G.group):order
  f.box.replaceChildren(bar,...show.length?show.map(([g,l])=>{l.sort(by);const n=G.group?l.length:12;return el('section',{class:'tgroup'},el('h2',{},g,' ',el('span',{class:'n'},num(l.length)),l.length>n&&el('button',{class:'every',onclick:go1(g)},'Show all')),el('div',{class:'tiles'},l.slice(0,n).map(tile)))}):[el('p',{class:'end'},'No tags found.')]);bar.scrollLeft=x0;again=()=>{run=me}
}

async function performer(id){
  const me=run=++serial;watcher?.disconnect();const p=await get('/d/performer/'+id);if(me!==run)return;main.dataset.frame='performer'
  const a=age(p.birthdate),years=[p.career_start,p.career_end].map(x=>x&&x.slice(0,4)),n=el('span',{class:'n'}),box=el('div')
  const facts=(t,r)=>{r=r.filter(x=>x[1]!=null&&x[1]!=='');return r.length&&el('section',{class:'facts'},el('h4',{},t),el('dl',{},r.map(([k,v])=>el('div',{},el('dt',{},k),el('dd',{},v)))))}
  const m=p.bust?[[`${p.bust}${p.cup||''}`,'Bust'],[p.waist,'Waist'],[p.hips,'Hips']].filter(x=>x[0]):[];if(p.type)m.push([p.type,'Breasts'])
  const host=u=>{try{return new URL(u).hostname.replace(/^www\./,'')}catch{return null}},links=[...new Map(p.urls.filter(u=>/^https?:/.test(u)).map(u=>[host(u),u])).entries()]
  const aka=p.aliases.slice(0,5).join(', ')+(p.aliases.length>5?` and ${p.aliases.length-5} more`:'')
  main.replaceChildren(el('div',{class:'hero'},photo(p,'(max-width:760px) 94vw, 380px'),el('div',{class:'id'},
      el('button',{class:'back',onclick:()=>history.length>1?history.back():location.hash='#/performers'},icon('back'),'Back'),
      el('h1',{},p.name),aka&&el('p',{class:'aka'},'Also '+aka),
      el('p',{class:'quick'},a!=null&&el('b',{},p.death_date?`${age(p.birthdate,p.death_date)} at death`:`${a} years`),p.country&&el('span',{},country(p.country)),p.height&&el('span',{},`${p.height} cm`),p.rating&&stars(p.rating)),
      m.length>0&&el('div',{class:'sizes'},m.map(([v,k])=>el('div',{},el('b',{},String(v)),el('span',{},k)))),meta.buttons('performer',id),
      el('div',{class:'groups'},facts('About',[['Born',day(p.birthdate)],['Died',day(p.death_date)],['Country',p.country&&country(p.country)],['Ethnicity',p.ethnicity],['Active',years[0]&&`${years[0]} to ${years[1]||'now'}`]]),facts('Looks',[['Hair',p.hair_color],['Eyes',p.eye_color],['Height',p.height&&[`${p.height} cm`,p.body.height?.toLowerCase()].filter(Boolean).join(', ')],['Shape',p.body.shape],['Weight',p.weight&&`${p.weight} kg`],['Breast size',p.body.breasts],['Butt',p.body.butt],['Tattoos',p.tattoos],['Piercings',p.piercings]])),
      p.details&&el('p',{class:'bio'},p.details),
      links.length>0&&el('p',{class:'links'},links.slice(0,6).map(([h,u])=>el('a',{href:u,target:'_blank',rel:'noreferrer noopener'},h)),links.length>6&&el('span',{},`+${links.length-6}`)))),
    el('div',{class:'head'},el('h2',{},'Scenes ',n),el('div',{class:'chips'})),box)
  detail=q=>grid(box,sceneAsk(query({...blank(),q},{field:'performers',op:'any',value:[id]})),s=>sceneCard(s,p.birthdate),t=>n.textContent=num(t));detail('')
}
const people2=a=>a.length<3?a.join(' and '):a.slice(0,-1).join(', ')+' and '+a.at(-1)
async function scene(id,from){
  const me=run=++serial;watcher?.disconnect();const[s,x]=await Promise.all([get('/api/v1/scenes/'+id),get('/d/scene/'+id)]);if(me!==run)return
  main.dataset.frame='scene';titled=(s.title||'Untitled')+' · Alcova';name()
  const size=s.file?.height>=2000?'4K':s.file?.height?s.file.height+'p':null,who=x.performers.length?x.performers:s.performers,order=g=>g==='FEMALE'?0:1
  const view=player({id,title:s.title||'Untitled',duration:s.duration,ratio:s.file?.width&&s.file.height?s.file.width/s.file.height:16/9,markers:s.markers,sprite:x.sprite,icon,el,time,back:()=>history.length>1?history.back():location.hash='#/scenes'})
  const groups=new Map();for(const t of x.tags.length?x.tags:s.tags.filter(t=>!t.name.startsWith('['))){const g=t.group||'Other';groups.set(g,[...groups.get(g)||[],t])}
  // Groups of one or two would each take a line, so they share the last one.
  const big=[...groups].filter(([g,t])=>g!=='Other'&&t.length>2).sort((a,b)=>b[1].length-a[1].length),small=[...groups].filter(([g,t])=>g==='Other'||t.length<3).flatMap(([,t])=>t),tags=small.length?[...big,[big.length?'Also':'All',small]]:big
  let mine=s.rating?Math.round(s.rating/20):0;const note=el('small',{}),rate=el('div',{class:'rate',role:'group','aria-label':'Your rating'}),draw=()=>rate.replaceChildren(...[1,2,3,4,5].map(n=>el('button',{class:n<=mine?'on':null,'aria-label':`${n} of 5`,'aria-pressed':String(n===mine),onclick:()=>{mine=mine===n?0:n;note.textContent='Not saved in this mockup';draw()}},'★')),note);draw();const fix=meta.buttons('scene',id)
  const marks=s.markers.length>0&&el('section',{class:'marks'},el('h2',{},'Moments ',el('span',{class:'n'},s.markers.length)),el('div',{class:'row'},s.markers.map(m=>el('button',{class:'mk','data-t':m.seconds,onclick:()=>{view.seek(m.seconds);if(innerWidth>760)scrollTo({top:0,behavior:'smooth'})}},moving(el('span',{class:'pic'},(()=>{const i=el('img',{src:`/d/moment/${id}/${Math.floor(m.seconds)}`,alt:'',loading:'lazy',decoding:'async'});i.onerror=()=>i.remove();return i})(),el('span',{class:'len'},time(m.seconds))),`${id}/${Math.floor(m.seconds)}`),el('span',{class:'what'},m.title)))))
  const links=[...new Map(x.urls.filter(u=>/^https?:/.test(u)).map(u=>{try{return[new URL(u).hostname.replace(/^www\./,''),u]}catch{return null}}).filter(Boolean))]
  const text=el('p',{class:'about'},s.details),rest=el('div',{class:'row wide'}),more=el('section',{class:'same'},el('h2',{},`More with ${people2(who.slice(0,3).map(p=>p.name))}`),rest)
  main.replaceChildren(el('div',{class:'scene'},el('div',{class:'stage'},view.box),
    el('div',{class:'facts2'},el('p',{class:'from'},s.studio&&el('button',{onclick:()=>pick('studio',s.studio)},s.studio.name),s.date&&el('time',{},day(s.date))),el('h1',{},s.title||'Untitled'),
      el('p',{class:'quick'},[time(s.duration),size,s.play_count>0&&`watched ${s.play_count===1?'once':s.play_count+' times'}`].filter(Boolean).map(t=>el('span',{},t))),rate,fix,
      who.length>0&&el('div',{class:'cast'},[...who].sort((a,b)=>order(a.gender)-order(b.gender)).map(p=>{const a=s.date?age(p.birthdate,s.date):null;return el('a',{class:'fp',href:'#/performer/'+p.id},photo(p,'90px'),el('span',{},p.name,a!=null&&el('small',{},`${a} at the time`)))}))),
    el('div',{class:'under'},marks,s.details&&el('section',{},el('h2',{},'About'),text,s.details.length>420&&(text.classList.add('cut'),el('button',{class:'every',onclick:e=>{text.classList.remove('cut');e.target.remove()}},'Read more'))),
      tags.length>0&&el('section',{class:'tagged'},el('h2',{},'Tags ',el('span',{class:'n'},tags.reduce((n,g)=>n+g[1].length,0))),tags.map(([g,t])=>el('div',{class:'tg'},el('h3',{},g),el('div',{},t.sort((a,b)=>(a.n||0)-(b.n||0)).map(t=>el('button',{class:'ft',onclick:()=>pick('tags',t)},t.name)))))),
      el('section',{class:'file'},el('h2',{},'File'),el('p',{},[s.file?.width&&`${s.file.width} × ${s.file.height}`,s.file?.video_codec,s.file?.audio_codec,s.file?.frame_rate&&`${Math.round(s.file.frame_rate*100)/100} frames/s`,s.file?.size&&`${(s.file.size/1e9).toFixed(2)} GB`].filter(Boolean).join(' · ')),links.length>0&&el('p',{class:'links'},links.slice(0,6).map(([h,u])=>el('a',{href:u,target:'_blank',rel:'noreferrer noopener'},h)))),
      who.length>0&&more)))
  if(s.file?.missing)view.fail('The file is missing from disk.')
  else{const stop=play(view.video,id,view.fail,h=>view.video.dataset.how=h);leave=()=>{view.close();stop()};if(sfwOn())hush(view.video);view.start();if(from)view.video.addEventListener('loadedmetadata',()=>view.video.currentTime=from,{once:true})}
  view.onmoment(i=>main.querySelectorAll('.mk').forEach((m,k)=>{if(m.classList.toggle('now',k===i)){const r=m.parentElement;r.scrollTo({left:m.offsetLeft-r.offsetLeft-r.clientWidth/2+m.clientWidth/2,behavior:'smooth'})}}))
  if(who.length){const r=await get('/api/v1/scenes/query',{filter:{all:[{field:'performers',op:'any',value:who.filter(p=>p.gender!=='MALE').map(p=>p.id).concat(who.every(p=>p.gender==='MALE')?who.map(p=>p.id):[])}]},q:'',sort:'date',desc:true,offset:0,limit:25});if(me!==run)return;const c=r.items.filter(o=>o.id!==id).slice(0,24);c.length?rest.append(...c.map(o=>sceneCard(o))):more.remove()}
}
function panel(on){root.classList.toggle('open',on);$('#filter').setAttribute('aria-expanded',String(on));if(on)side.querySelector('.x')?.focus({preventScroll:true})}
const kept=new Map(),mark=()=>page==='performer'||page==='scene'?'':JSON.stringify(state());let at=null,lastY=0
history.scrollRestoration='manual';addEventListener('scroll',()=>lastY=scrollY,{passive:true})
function go(){
  const[,p,id,from]=location.hash.split('/')
  if(at!=null&&at!==location.hash&&page!=='scene'&&again){kept.set(at,{main:[...main.childNodes],side:[...side.childNodes],frame:main.dataset.frame,y:lastY,again,detail,mark:mark(),q:qbox.value});if(kept.size>8)kept.delete(kept.keys().next().value)}
  watcher?.disconnect();run=++serial;fid++;leave?.();leave=again=null;at=location.hash
  page=['performers','performer','scene','moments','tags','settings','new'].includes(p)?p:'scenes';if($('#menu').matches(':popover-open'))$('#menu').hidePopover();const k=kept.get(at)
  root.dataset.page=page;panel(false);document.querySelectorAll('[data-page]').forEach(a=>a!==root&&a.toggleAttribute('aria-current',page.startsWith(a.dataset.page.slice(0,-1))))
  qbox.placeholder={performers:'Search performers',performer:'Search their scenes',moments:'Search moments',tags:'Search tags',settings:'Search settings'}[page]||'Search scenes';qbox.setAttribute('aria-label',qbox.placeholder)
  if(k&&k.mark===mark()){main.replaceChildren(...k.main);side.replaceChildren(...k.side);main.dataset.frame=k.frame;detail=k.detail;qbox.value=k.q;badge();again=k.again;again();$('.plays')?.draw();lookAgain();titled='Alcova';name();return scrollTo(0,k.y)}
  detail=null;qbox.value=page==='performer'||page==='scene'||page==='new'?'':state().q;titled='Alcova';name();scrollTo(0,0)
  Promise.resolve(page==='performer'?performer(+id):page==='scene'?scene(+id,+from||0):draws()()).catch(e=>{main.dataset.frame='';main.replaceChildren(el('p',{class:'end'},"Couldn't load this page: "+e.message))})
}
let typing=0;qbox.addEventListener('input',()=>{clearTimeout(typing);typing=setTimeout(()=>{const v=qbox.value.trim();if(page==='performer')detail?.(v);else if(page==='scene'||page==='new'){S=blank();S.q=v;location.hash='#/scenes'}else{state().q=v;draws()()}},160)})
const settings=()=>drawSettings(location.hash.split('/')[2]||'',Z.q)
// Choices for this device. Yes and no are kept as "on" and "off".
const device={get:(k,first)=>{if(k==='clips')return(localStorage.clips??(calm?'off':'on'))==='on';const v=localStorage[k];return v==null?first:v==='on'?true:v==='off'?false:v},set:(k,v)=>{localStorage[k]=v===true?'on':v===false?'off':v;apply()}}
const light=matchMedia('(prefers-color-scheme:light)');light.onchange=()=>apply()
// SFW mode: covers pictures, videos and words, and turns the sound off. All open tabs follow.
function hush(v){if(!v.muted){v.muted=true;v.dataset.hushed=1}}
function apply(){
  const m=device.get('mode','dark'),was=root.hasAttribute('data-sfw'),on=localStorage.sfw==='on';root.dataset.mode=m==='auto'?light.matches?'light':'dark':m;shown()
  root.dataset.pics=device.get('sfwPics','blur');root.toggleAttribute('data-words',device.get('sfwWords',true));root.toggleAttribute('data-peek',device.get('sfwPeek',false));root.toggleAttribute('data-sfw',on)
  document.querySelectorAll('.sfwb').forEach(b=>{b.setAttribute('aria-pressed',String(on));b.querySelector('use').setAttribute('href',on?'#i-hide':'#i-show')});name()
  if(was!==on){const v=$('.player video');if(v){if(on)hush(v);else if(v.dataset.hushed){v.muted=false;delete v.dataset.hushed}}}
  $('.plays')?.draw();lookAgain()
}
const setSfw=on=>{localStorage.sfw=on?'on':'off';apply()},swap=()=>{setSfw(!sfwOn());if(page==='settings')settings()}
const drawSettings=settingsPage({el,icon,num,get,main,local:device,sfw:sfwOn,setSfw})
document.querySelectorAll('.sfwb').forEach(b=>b.onclick=()=>{swap();if($('#menu').matches(':popover-open'))$('#menu').hidePopover()});addEventListener('sfw',swap)
addEventListener('storage',()=>{apply();if(page==='settings')settings()});addEventListener('keydown',e=>{if(e.altKey&&!e.ctrlKey&&!e.metaKey&&e.code==='KeyS'){e.preventDefault();swap()}},true)
const shown=()=>$('#mode span').textContent=root.dataset.mode==='dark'?'Light colours':'Dark colours'
const meta=metadata({el,icon,num,get,main,time,day,img,photo,country});meta.badge()
$('#mode').onclick=()=>device.set('mode',root.dataset.mode==='dark'?'light':'dark')
$('#filter').onclick=$('#dfilter').onclick=()=>panel(!root.classList.contains('open'));$('#veil').onclick=()=>panel(false);
// Search everything. The back button closes it, as people expect on a phone.
const dlg=$('#find'),fq=$('#fq'),found=$('#found');let asked=0,waiting=0
function openFind(){if(dlg.open)return;panel(false);fq.value='';found.replaceChildren(hint());history.pushState(null,'');dlg.showModal();fq.focus()}
const closeFind=()=>{if(dlg.open){dlg.close();history.back()}},hint=()=>el('p',{class:'hint'},'Type a title, a name or a tag. Other names count too.')
const to=(hash,before)=>e=>{e.preventDefault();asked++;before?.();dlg.close();if(location.hash===hash){history.back();go()}else location.replace(hash)}
async function look(){
  const me=++asked,q=fq.value.trim();if(!q)return found.replaceChildren(hint())
  const[f,s]=await Promise.all([get('/d/find?q='+encodeURIComponent(q)),get('/api/v1/scenes/query',{filter:{all:[]},q,sort:'date',desc:true,offset:0,limit:6})]).catch(e=>{if(me===asked)found.replaceChildren(el('p',{class:'hint'},"Couldn't search: "+e.message));return[]});if(me!==asked||!f)return
  const part=(t,k,cls,more)=>k.length&&el('section',{},el('h4',{},t,more),el('div',{class:cls},k)),also=x=>x.also&&el('small',{},'also '+x.also)
  const k=[part('Performers',f.performers.map(p=>el('a',{class:'fp',href:'#/performer/'+p.id,onclick:to('#/performer/'+p.id)},photo(p,'90px'),el('span',{},p.name,also(p)||el('small',{},num(p.scenes)+' scenes')))),'fps'),
    part('Tags',f.tags.map(t=>el('button',{class:'ft',onclick:to('#/scenes',()=>only('tags',t))},t.name,also(t),el('i',{},num(t.scenes)))),'fts'),
    part('Studios',f.studio.map(t=>el('button',{class:'ft',onclick:to('#/scenes',()=>only('studio',t))},t.name,also(t),el('i',{},num(t.scenes)))),'fts'),
    part('Scenes',s.items.map(x=>el('a',{class:'fs',href:'#/scene/'+x.id,onclick:to('#/scene/'+x.id)},el('span',{class:'pic'},img('/d/cover/'+x.id,'150px')),el('span',{},el('b',{},x.title||'Untitled'),el('small',{},[x.performers.slice(0,3).map(p=>p.name).join(', '),x.studio?.name].filter(Boolean).join(' · '))))),'fss',s.total>6&&el('button',{class:'every',onclick:to('#/scenes',()=>{S=blank();S.q=q})},`All ${num(s.total)}`))].filter(Boolean)
  found.replaceChildren(...k.length?k:[el('p',{class:'hint'},`Nothing found for “${q}”.`)]);found.scrollTop=0
}
fq.oninput=()=>{clearTimeout(waiting);waiting=setTimeout(look,110)}
dlg.oncancel=e=>{e.preventDefault();closeFind()};dlg.onclick=e=>{if(e.target===dlg)closeFind()};$('#fx').onclick=closeFind;addEventListener('popstate',()=>{if(dlg.open){asked++;dlg.close()}})
dlg.onkeydown=e=>{const a=[...found.querySelectorAll('a,button')],i=a.indexOf(document.activeElement);if(e.key==='ArrowDown'){e.preventDefault();a[Math.min(a.length-1,i+1)]?.focus()}else if(e.key==='ArrowUp'){e.preventDefault();i<=0?fq.focus():a[i-1].focus()}else if(e.key==='Enter'&&document.activeElement===fq){e.preventDefault();found.querySelector('a,section>div button')?.click()}}
$('#all').onclick=$('#dsearch').onclick=openFind
addEventListener('keydown',e=>{if((e.ctrlKey||e.metaKey)&&e.key==='k'){e.preventDefault();openFind();return}if(dlg.open)return;if(e.key==='Escape')panel(false);if(e.key==='/'&&!/INPUT|SELECT/.test(document.activeElement.tagName)){e.preventDefault();qbox.focus()}})
if(!location.hash&&device.get('start','scenes')!=='scenes')history.replaceState(null,'','#/'+device.get('start'));addEventListener('hashchange',go);apply();go()
