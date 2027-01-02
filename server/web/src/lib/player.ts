// @ts-nocheck: taken over from the mockup as it is; src/lib/player.ts is covered by the browser tests.
// Controls around the video: moments on the timeline, pictures while searching, keys and taps.
import { picture } from './api'
import { start, stop } from './clips'
import { el, icon } from './dom'
import { time } from './format'
import { jumping } from './jump'
import { at as spotAt, before, type Spot } from './sparks'
type Mark = { id?: number; seconds: number; title: string }
type Sheet = { url: string; w: number; h: number } | null
export type Player = { /** Where someone gave sparks, as marks over the line */ sparks(l: Spot[], cast?: { id: number; name: string; picture?: string | null }[]): void; /** Another key of the page's own */ key(k: string, f: () => void): void; box: HTMLElement; video: HTMLVideoElement; seek(t: number): void; /** Shows the frame there in place of the video, while a finger goes over another line than its own */ look(t: number, near: boolean): void; /** The finger is gone: on to there, or back to the video */ settle(t: number | null): void; /** The sheet of small pictures, when it is here */ sprite(s: Sheet): void; /** Moments changed */ marks(l: Mark[]): void; /** Another cover */ cover(url: string): void; onmoment(f: (i: number) => void): void; /** Another thing to do from here, with a key: shown among the controls */ also(name: string, key: string, sign: string, f: () => void): void; /** Captions were found: a button that goes to the next */ captions(turn: () => string): void; /** Where the intro ends: a button goes there until then. Null takes it away. `self`: it goes there as the video starts, with a way back */ skip(to: number | null, self?: boolean): void; /** What is on when, as colours along the line */ acts(l: { from: number; to: number; color: string }[]): void; /** Where someone stopped before: a button on the video goes on from there. Null takes it away */ resume(at: number | null, f?: () => void): void; fail(why: string): void; start(at: number, autoplay: boolean): void; close(): void }
export function player({title,poster,duration,ratio,markers,sprite,back,frame=null}: { title: string; poster: string | null; duration: number | null; ratio: number; markers: Mark[]; sprite: Sheet; back: () => void; /** Where a frame of it is, for looking ahead */ frame?: ((at: number, exact: boolean, near: boolean) => string) | null }): Player {
  const video=el('video',{playsinline:true,preload:'auto',poster,'aria-label':title}),btn=(n,label,f,cls)=>el('button',{class:cls||null,'aria-label':label,title:label,onclick:e=>{e.stopPropagation();f();wake()}},icon(n))
  let initialPosition = 0, playOnMetadata = false
  const len=()=>duration||(isFinite(video.duration)?video.duration:0)||0
  const play = () => {
    playOnMetadata = !video.hasAttribute('src')
    if (!playOnMetadata) video.play().catch(() => { if (!gone) state() })
  }
  const toggle=()=>video.paused?play():video.pause()
  const position=t=>{video.currentTime=Math.max(0,Math.min(t,Math.max(0,len()-.2)));paint()}
  const seek=t=>{if(video.readyState)position(t);else initialPosition=t;play()}
  const skip=d=>position(video.currentTime+d)
  const metadata = () => { if (initialPosition > 0) position(initialPosition); if (playOnMetadata && video.paused) play() }
  const full=()=>{if(document.fullscreenElement)document.exitFullscreen();else if(box.requestFullscreen)box.requestFullscreen().then(()=>{if(ratio>1)screen.orientation?.lock?.('landscape').catch(()=>{})}).catch(()=>{});else video.webkitEnterFullscreen?.()}
  const pp=btn('pause','Play or pause (space)',toggle),big=btn('play','Play',toggle,'big'),mute=btn('sound','Sound (m)',()=>{video.muted=!video.muted}),vol=el('input',{type:'range',min:0,max:1,step:.05,'aria-label':'Volume',oninput:e=>{video.volume=+e.target.value;video.muted=!+e.target.value}})
  const now=el('span',{class:'t'},'0:00'),done=el('i',{class:'done'}),have=el('i',{class:'have'}),knob=el('i',{class:'knob'}),tip=el('div',{class:'tip',hidden:true}),shot=el('span',{class:'shot'}),word=el('span',{class:'word'}),seen=el('img',{alt:'',decoding:'async'}),faces=el('span',{class:'faces'}),card=el('span',{class:'pic spot',hidden:true},seen,faces)
  const tick=(m:Mark)=>{const t=el('i',{class:'tick2'});t.style.left=100*m.seconds/(duration||1)+'%';return t}
  let ticks=markers.map(tick),liked:Spot[]=[],cast=[],flecks:HTMLElement[]=[]
  // A bolt for each place, and a glow behind it that is stronger and wider with more sparks. Glows that touch add up.
  const fleck=(s:Spot)=>[el('i',{class:'glow'}),el('i',{class:'fleck'},icon('bolt'))].map(t=>{t.style.left=100*s.seconds/(len()||1)+'%';t.style.setProperty('--n',String(Math.min(5,s.n)));return t})
  const reach=px=>px*len()/(line.clientWidth||1)
  const acts=el('i',{class:'acts',hidden:true})
  const line=el('div',{class:'line',role:'slider',tabindex:0,'aria-label':'Position','aria-valuemin':0,'aria-valuemax':Math.round(duration||0)},el('b',{},have,done,acts,...ticks),knob)
  tip.append(shot,card,word);const wait=el('span',{class:'wait',hidden:true}),msg=el('p',{class:'oops',hidden:true}),jump=el('span',{class:'jump',hidden:true}),goon=el('button',{class:'goon',hidden:true}),past=el('button',{class:'past',hidden:true,title:'Skip intro (s)',onclick:e=>{e.stopPropagation();over()}},'Skip intro')
  let intro:number|null=null,bySelf=false,went=false,undo=0
  const over=()=>{if(undo){undo=0;past.textContent='Skip intro';seek(0);return}if(intro!=null&&video.currentTime<intro-1)seek(intro)}
  // Once, and only when it plays from the beginning: not where someone went themselves, and not while going on from before is offered.
  const itself=()=>{if(!bySelf||went||intro==null||video.paused||!goon.hidden||video.currentTime>3||initialPosition>0||intro<4)return;went=true;seek(intro);undo=performance.now()+6000;past.textContent='Play the intro';paint();setTimeout(()=>{undo=0;past.textContent='Skip intro';paint()},6000)}
  const bar=el('div',{class:'ctl'},el('div',{class:'track'},tip,line),el('div',{class:'btns'},pp,btn('less','Back 10 seconds',()=>skip(-10)),btn('more','Forward 10 seconds',()=>skip(10)),el('span',{class:'time'},now,' / '+time(duration)),el('span',{class:'gap'}),mute,vol,btn('full','Full screen (f)',full)))
  let own:Record<string,()=>void>={}
  const box=el('div',{class:'player show'},video,el('div',{class:'shade'}),btn('back','Back',back,'pback'),btn(document.documentElement.hasAttribute('data-sfw')?'hide':'show','SFW mode (Alt S)',()=>dispatchEvent(new Event('sfw')),'psfw sfwb'),wait,jump,big,msg,goon,past,bar);box.style.setProperty('--ratio',Math.max(.56,Math.min(ratio,2.4)))
  // The sheet of small pictures can come after the player: the page doesn't wait for it.
  const useSprite=(x:Sheet)=>{sprite=x;if(x){const k=176/x.w;shot.style.cssText=`width:176px;height:${x.h*k}px;background-image:url(${x.url});background-size:${900}% ${900}%`;shot.hidden=!card.hidden}else shot.hidden=true;jumps?.sheet(x)};let jumps=null;useSprite(sprite)
  const name=t=>{let r='';for(const m of markers)if(m.seconds<=t+.5)r=m.title;return r}
  let drag=null,idle=0,moment=-2,tell=()=>{},gone=false
  const paint=()=>{const d=len(),t=drag??video.currentTime;if(!d)return;done.style.width=knob.style.left=100*t/d+'%';now.textContent=time(t);line.setAttribute('aria-valuenow',Math.round(t));line.setAttribute('aria-valuetext',time(t));let e=0;for(let i=0;i<video.buffered.length;i++)if(video.buffered.start(i)<=video.currentTime+.5)e=Math.max(e,video.buffered.end(i));have.style.width=100*Math.min(1,e/d)+'%';past.hidden=!undo&&(intro==null||t>=intro-1)
    let i=-1;markers.forEach((m,k)=>{if(m.seconds<=t+.5)i=k});if(i!==moment){moment=i;tell(i)}}
  const wake=()=>{box.classList.add('show');clearTimeout(idle);idle=setTimeout(()=>{if(!video.paused&&drag==null&&!bar.matches(':focus-within:has(:focus-visible)'))box.classList.remove('show')},2600)}
  const pos=e=>{const r=line.getBoundingClientRect();return Math.max(0,Math.min(1,(e.clientX-r.left)/r.width))*len()}
  // At a spark or a moment: its own picture, and then a few seconds of it. Until the picture is here, or without one, the small one stays.
  const spark=t=>spotAt(liked,t,reach(9)),mark=t=>spotAt(markers,t,reach(6))
  let about='',clip='';const plain=()=>{if(!about)return;about='';stop(card);card.hidden=true;shot.hidden=!sprite}
  const hush=()=>{tip.hidden=true;plain()}
  const closer=t=>{const l=spark(t),m=l?null:mark(t),of=l?.id?'me/sparks/'+l.id:m?.id?'moments/'+m.id:'';if(!of)return plain()
    const from=l?before(l):m.seconds,key=of+'@'+from;faces.replaceChildren(...(l?.who??[]).map(i=>cast.find(c=>c.id===i)).filter(c=>c?.picture).slice(0,3).map(c=>el('span',{class:'photo'},el('img',{src:picture(c.picture,480),alt:''}))))
    if(key===about)return;plain();about=key;clip=`/api/v1/${of}/clip?at=${from}`;seen.src=`/api/v1/${of}/picture?at=${from}&w=480`}
  seen.onload=()=>{if(!about)return;card.hidden=false;shot.hidden=true;if(!document.documentElement.hasAttribute('data-sfw'))start(card,clip,250)}
  const wide=()=>!card.hidden||about?Math.round(Math.max(72,Math.min(146,box.clientHeight-130))*16/9):190
  const peek=(e,t)=>{closer(t);card.style.width=wide()+'px';const r=line.getBoundingClientRect(),w=Math.min(wide(),r.width),x=Math.max(w/2,Math.min(r.width-w/2,e.clientX-r.left));tip.hidden=false;tip.style.left=x+'px';const l=spark(t),m=!l&&mark(t);word.textContent=[time(l||m?(l||m).seconds:t),m?m.title:name(t),l&&(l.n===1?'1 spark':l.n+' sparks')].filter(Boolean).join('  ');if(sprite){const i=Math.min(80,Math.floor(81*t/len()));shot.style.backgroundPosition=`${12.5*(i%9)}% ${12.5*Math.floor(i/9)}%`}}
  // The frame fills the player here too. On a short video each step is small, so a frame that is some seconds off is no use.
  const ahead=()=>jumps.look(drag,len()/line.clientWidth<1)
  let pressed=0;line.onpointerdown=e=>{e.preventDefault();pressed=e.clientX;line.setPointerCapture(e.pointerId);line.focus({preventScroll:true});drag=pos(e);ahead();peek(e,drag);paint();wake()}
  line.onpointermove=e=>{const t=pos(e);if(drag!=null){drag=t;ahead();paint();peek(e,t);wake()}else if(e.pointerType==='mouse')peek(e,t)}
  line.onpointerup=e=>{if(drag==null)return;
    // What the card shows is what plays: letting go at a spark goes to a little before it. A moment does so for a press only, as there can be many.
    const s=spark(drag),m=!s&&Math.abs(e.clientX-pressed)<4&&mark(drag),t=s?before(s):m?m.seconds:drag;drag=null;hush();jumps.settle(t)};line.onpointercancel=()=>{drag=null;hush();jumps.settle(null);paint()};line.onpointerleave=()=>{if(drag==null)hush()}
  // A click plays or pauses. On a touch screen the first tap only brings the controls, and one while they are there plays or pauses.
  // Two taps at a side skip, with or without the controls, so there a tap that would pause waits to see whether another comes.
  // The wait ends with nothing done when it turns out to be something else: a scroll, a control, or leaving.
  const TWICE=320;let kind='mouse',side=0,sum=0,hide=0,late=0,twice=false,shown=true,from=null;const surface=e=>e.target===video||e.target.classList.contains('shade')
  const sideOf=e=>{const r=box.getBoundingClientRect(),x=(e.clientX-r.left)/r.width;return x<.35?-1:x>.65?1:0},forget=()=>{clearTimeout(late);late=0;twice=false}
  const jumpBy=s=>{sum=hide&&Math.sign(sum)===s?sum+10*s:10*s;skip(10*s);jump.textContent=(s>0?'+':'−')+Math.abs(sum)+' s';jump.className='jump '+(s>0?'r':'l');jump.hidden=false;clearTimeout(hide);hide=setTimeout(()=>{jump.hidden=true;hide=0;sum=0},700)}
  const note=t=>{jump.textContent=t;jump.className='jump mid';jump.hidden=false;clearTimeout(hide);hide=0;sum=0;clearTimeout(noted);noted=setTimeout(()=>{if(!hide)jump.hidden=true},1200)};let noted=0
  let touched=-Infinity;box.onpointerdown=e=>{kind=e.pointerType;touched=performance.now();if(kind!=='touch')return;const s=surface(e)?sideOf(e):0,again=s&&s===side&&(late||hide);forget();twice=!!again;shown=box.classList.contains('show');from=[e.clientX,e.clientY]}
  box.onpointercancel=()=>{forget();from=null}
  box.onclick=e=>{if(!surface(e))return;if(kind!=='touch'){toggle();return wake()}
    if(!from||Math.hypot(e.clientX-from[0],e.clientY-from[1])>12)return forget()
    const s=sideOf(e),again=twice&&s===side;forget();side=s
    const act=shown;if(again)jumpBy(s);else if(s)late=setTimeout(()=>{late=0;if(act&&!gone&&box.isConnected)toggle()},TWICE);else if(act)toggle()
    wake()}
  box.ondblclick=e=>{if(surface(e)&&kind!=='touch')full()};box.onpointermove=e=>{if(e.pointerType==='mouse')wake()};box.onpointerleave=()=>{if(!video.paused&&drag==null&&kind==='mouse')box.classList.remove('show')}
  jumps=jumping({box,video,frame,len,aim:t=>{drag=t;paint();wake()},go:position,forget});jumps.sheet(sprite)
  const state=()=>{pp.replaceChildren(icon(video.paused?'play':'pause'));box.classList.toggle('paused',video.paused);big.hidden=!video.paused||!msg.hidden;if(video.paused)box.classList.add('show');else wake()},sound=()=>{mute.replaceChildren(icon(video.muted||!video.volume?'mute':'sound'));vol.value=video.muted?0:video.volume}
  video.onplay=()=>{jumps.hint(false);state()};
  // Not at the end, nor when something else paused it, such as a window that opens over it.
  video.onpause=()=>{state();if(!gone&&!video.ended&&!document.querySelector('dialog[open]')&&performance.now()-touched<1000)jumps.remind()};video.addEventListener('playing',itself);video.onvolumechange=sound;video.ontimeupdate=video.onprogress=paint;video.onended=state;let slow=0;video.onwaiting=video.onseeking=()=>{clearTimeout(slow);slow=setTimeout(()=>wait.hidden=false,350)};video.onplaying=video.onseeked=video.oncanplay=()=>{clearTimeout(slow);wait.hidden=true}
  const step=d=>{const t=video.currentTime,m=d>0?markers.find(m=>m.seconds>t+1):markers.filter(m=>m.seconds<t-3).at(-1);if(m)seek(m.seconds)}
  const keys=e=>{if(e.ctrlKey||e.metaKey||e.altKey||document.querySelector('dialog[open]')||e.target.matches('input,select,textarea'))return;const onButton=e.target.closest('button,a'),k={' ':toggle,k:toggle,ArrowLeft:()=>skip(-10),ArrowRight:()=>skip(10),j:()=>skip(-10),l:()=>skip(10),f:full,m:()=>video.muted=!video.muted,n:()=>step(1),p:()=>step(-1),...(intro!=null&&{s:over}),...own}[e.key];if(!k||e.key===' '&&onButton)return;e.preventDefault();k();wake()}
  addEventListener('keydown',keys);state();sound();paint()
  return{sparks:(l,of=[])=>{liked=l;cast=of;flecks.forEach(f=>f.remove());flecks=l.flatMap(fleck);(line.firstChild as HTMLElement).append(...flecks)},key:(k,f)=>{own={...own,[k]:f}},box,video,seek,look:(t,near)=>{drag=t;jumps.look(t,near);paint();wake()},settle:t=>{drag=null;jumps.settle(t);paint()},sprite:useSprite,cover:u=>{if(video.getAttribute('poster')!==u)video.poster=u},acts:l=>{const at=t=>(100*t/(len()||1)).toFixed(2)+'%';acts.hidden=!l.length;acts.style.background=l.length?`linear-gradient(90deg,${l.flatMap((p,i)=>[`#0000 ${at(i?l[i-1].to:0)} ${at(p.from)}`,`${p.color} ${at(p.from)} ${at(p.to)}`]).join()},#0000 ${at(l.at(-1)!.to)})`:''},skip:(t,self=false)=>{intro=t;bySelf=self;paint();itself()},marks:l=>{ticks.forEach(t=>t.remove());markers.splice(0,markers.length,...l);ticks=markers.map(tick);(line.firstChild as HTMLElement).append(...ticks);moment=-2;paint()},also:(name,key,sign,f)=>{if(key)own={...own,[key]:f};mute.before(btn(sign,key?`${name} (${key})`:name,f,'also1'))},captions:turn=>{const f=()=>{note(turn())};own={...own,c:f};box.append(btn('captions','Captions (c)',f,'pcc'))},onmoment:f=>{tell=f;moment=-2;paint()},resume:(at,f)=>{goon.hidden=at==null;if(at==null)return;goon.textContent='Resume '+time(at);goon.setAttribute('aria-label','Resume at '+time(at));goon.onclick=e=>{e.stopPropagation();goon.hidden=true;f?.();seek(at);wake()}},fail:why=>{if(gone)return;goon.hidden=true;msg.textContent="Couldn't play this: "+why;msg.hidden=false;wait.hidden=true;big.hidden=true},
    start:(at,auto)=>{initialPosition=at;playOnMetadata=auto;video.addEventListener('loadedmetadata',metadata,{once:true})},close:()=>{gone=true;hush();jumps.close();video.removeEventListener('loadedmetadata',metadata);clearTimeout(idle);clearTimeout(slow);clearTimeout(hide);clearTimeout(noted);forget();removeEventListener('keydown',keys);if(document.fullscreenElement)document.exitFullscreen().catch(()=>{})}}
}
