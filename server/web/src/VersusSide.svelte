<script lang="ts">
  import type { Schemas } from './lib/api'
  import { device } from './lib/state.svelte'
  import { PLACED } from './lib/matchups'
  import type { Kind, Way } from './lib/versus'
  import Icon from './Icon.svelte'
  import Picture from './Picture.svelte'
  import VersusCups from './VersusCups.svelte'
  /** One of two to choose between: who it is, and below that its scenes, playing one after another. The pair after
   * this one is made too, but doesn't play: its videos are on their way already. */
  let { x, kind, way, many, low, live, chosen, rung, place, sound, onsound, give }: { x: Schemas['PairSide']; kind: Kind; way: 'left' | 'right'; /** Clips under each other */ many: number; /** Little height: who it is and the scenes are in one row */ low: boolean; live: boolean; chosen: Way | ''; rung?: Schemas['LadderRung']; place: number; sound: boolean; onsound: (on: boolean) => void; give: (w: Way) => void } = $props()
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches
  // Which scenes play, the upper one first.
  let shows = $state.raw([0, 1]), heard = $state<Record<number, boolean>>({}), moves = $state<Record<number, boolean>>({}), from: { x: number; y: number } | null = null, swiped = false
  const clips = $derived(shows.slice(0, many).filter(i => i < x.scenes.length)), first = $derived(x.scenes[clips[0]]), films = $derived(device.previews && !device.sfw && !still)
  const record = $derived(rung ? [`${rung.won} won`, `${rung.lost} lost`, ...(rung.same ? [`${rung.same} the same`] : [])].join(' · ') : 'No picks yet')
  const few = $derived(rung ? rung.won + rung.lost + rung.same : 0)
  const loud = $derived(!!first?.has_preview && films && heard[first.id] !== false)
  /** Plays while this pair is asked about. Only the upper one is heard. */
  const film = (sounds: boolean, on: boolean) => (v: HTMLVideoElement) => {
    if (!on) return v.pause()
    v.muted = !sounds
    // A browser may refuse sound until something was pressed. Then it plays without.
    v.play().catch(() => { if (!v.muted) { v.muted = true; onsound(false); v.play().catch(() => {}) } })
  }
  /** One that was pressed stays, over and over, until another is. */
  let held = $state(0)
  /** This one on top. The one that was there goes below it, so nothing jumps further than it has to. */
  function look(i: number) { held = x.scenes[i].id; if (i !== shows[0]) shows = [i, shows[0]] }
  /** The next scene in this place that isn't in the other. */
  function step(at: number, by = 1) {
    const n = x.scenes.length, other = many > 1 ? shows[1 - at] : -1
    if (n <= clips.length) return
    if (x.scenes[shows[at]]?.id === held) held = 0
    let i = shows[at]; do i = (i + by + n) % n; while (i === other)
    shows = shows.map((s, k) => (k === at ? i : s)); if (shows[0] === shows[1]) shows = [i, (i + 1) % n]
  }
  /** Whether a video has any sound, as far as the browser says. */
  function listen(e: Event, id: number) {
    const el = e.currentTarget as HTMLVideoElement & { mozHasAudio?: boolean; webkitAudioDecodedByteCount?: number; audioTracks?: { length: number } }
    if (el.currentTime > 0.5 && heard[id] == null) heard[id] = el.mozHasAudio ?? (el.audioTracks ? el.audioTracks.length > 0 : el.webkitAudioDecodedByteCount == null || el.webkitAudioDecodedByteCount > 0)
  }
  function lift(e: PointerEvent) {
    if (!from) return
    const dx = e.clientX - from.x, dy = e.clientY - from.y; from = null
    if (Math.abs(dx) > 36 && Math.abs(dx) > Math.abs(dy) * 1.5) { swiped = true; setTimeout(() => (swiped = false), 60); step(0, dx < 0 ? 1 : -1) }
  }
</script>

<section class="side" class:low class:won={chosen === way || chosen === 'tie'} class:lost={!!chosen && chosen !== 'tie' && chosen !== way} aria-label={x.name}>
  <!-- Over all of it, so that a click anywhere picks. What has a button of its own lies on top. -->
  <button class="choose" onclick={() => { if (!swiped) give(way) }} onpointerdown={e => (from = e.pointerType === 'touch' ? { x: e.clientX, y: e.clientY } : null)} onpointerup={lift} onpointercancel={() => (from = null)} aria-label="Pick {x.name}"></button>
  <div class="vswho">
    {#if x.picture}<span class="pic face" class:vslogo={kind === 'studio'} data-face={x.id}><Picture hash={x.picture} sizes="240px" /></span>{/if}
    <div class="vswords"><span class="vsname">{x.name}<kbd aria-hidden="true">{way === 'left' ? '←' : '→'}</kbd></span><span class="stands">{#if rung}<b>#{place}</b>{` · ${record}`}{:else}{record}{/if}{#if rung?.cups}{' '}<VersusCups n={rung.cups} />{/if}{#if few < PLACED}<span class="vspips" role="img" aria-label="{few} of {PLACED} picks to a place">{#each { length: PLACED } as _, i (i)}<i class:on={i < few}></i>{/each}</span>{/if}</span></div>
    {#if x.scenes.length > 1}<div class="looks" role="group" aria-label="Scenes of {x.name}">{#each x.scenes as c, i (c.id)}<button class="pic" aria-pressed={clips.includes(i)} aria-label="Look at {c.title}" title={c.title} onclick={() => look(i)}>{#if c.cover}<Picture hash={c.cover} sizes="(max-width:760px) 48px, 160px" />{/if}</button>{/each}</div>{/if}
  </div>
  {#each clips as i, at (x.scenes[i].id)}{@const c = x.scenes[i]}<div class="pic vsclip">
    {#if c.cover}<Picture hash={c.cover} sizes="(max-width:760px) 96vw, 800px" />{/if}
    {#if c.has_preview && films}<!-- svelte-ignore a11y_media_has_caption --><video {@attach film(sound && !at, live)} class:moves={moves[c.id]} src="/api/v1/scenes/{c.id}/preview" muted playsinline preload={live || !at ? 'auto' : 'metadata'} loop={x.scenes.length <= clips.length || held === c.id} onplaying={() => (moves[c.id] = true)} ontimeupdate={e => listen(e, c.id)} onended={() => step(at)}></video>{/if}
    {#if !at && loud}<button class="loud" aria-pressed={sound} aria-label="Sound of {x.name}" onclick={() => onsound(!sound)}><Icon name={sound ? 'sound' : 'mute'} /></button>{/if}
  </div>{/each}
  {#if chosen === way || chosen === 'tie'}<span class="stamp" aria-hidden="true"><Icon name={chosen === 'tie' ? 'same' : 'heart'} /></span>{/if}
</section>

<style>
  .side { position: relative; display: grid; gap: 10px; align-content: start; min-width: 0; padding: 10px; border-radius: calc(20px * var(--rs)); background: var(--pane); transition: opacity .12s, scale .12s, box-shadow .12s; }
  .side > :global(*) { position: relative; pointer-events: none; } .side .choose { position: absolute; inset: 0; border-radius: inherit; pointer-events: auto; touch-action: pan-y; } .looks, .loud { pointer-events: auto; }
  .pic { position: relative; display: block; overflow: hidden; border-radius: calc(14px * var(--rs)); background: var(--up); } .pic :global(img), video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .vsclip { width: 100%; aspect-ratio: 16 / 9; max-height: var(--clip, 36svh); } video { opacity: 0; transition: opacity .2s; } video.moves { opacity: 1; }
  .vswho { display: grid; grid-template: "face words" auto "face looks" 1fr / auto minmax(0, 1fr); gap: 8px 14px; min-width: 0; } .vswho:not(:has(.face)) { grid-template: "words" auto "looks" 1fr / minmax(0, 1fr); }
  .face { grid-area: face; width: 93px; height: 124px; } .face :global(img) { object-position: 50% 15%; } .vslogo { width: 150px; height: 94px; } .vslogo :global(img) { padding: 8%; object-fit: contain; object-position: 50%; }
  @media (min-width: 761px) { :global(.vspair:has(.face:not(.vslogo))) .vswho { min-height: 124px; } :global(.vspair:has(.vslogo)) .vswho { min-height: 94px; } }
  .vswords { grid-area: words; display: grid; gap: 2px; min-width: 0; } .vsname { font-weight: 680; font-size: 20px; line-height: 1.2; overflow-wrap: anywhere; } .stands { color: var(--dim); font-size: 14px; font-variant-numeric: tabular-nums; } .stands b { color: var(--accent); }
  kbd { display: none; margin-left: 8px; color: var(--dim); font: inherit; font-size: 13px; font-weight: 400; }
  .vspips { display: inline-flex; gap: 3px; margin-left: 8px; } .vspips i { width: 8px; height: 8px; border-radius: 50%; box-shadow: inset 0 0 0 1.5px var(--dim); } .vspips i.on { background: var(--good); box-shadow: 0 0 6px var(--good); }
  .side .stamp { position: absolute; z-index: 3; inset: 0; display: grid; place-items: center; width: 104px; height: 104px; margin: auto; border-radius: 50%; background: var(--accent); color: var(--on); box-shadow: 0 6px 40px #000a; animation: vsstamp .24s cubic-bezier(.2,1.9,.4,1); } .stamp :global(svg) { width: 54px; height: 54px; fill: currentColor; } @keyframes vsstamp { from { transform: scale(.2) rotate(-24deg); opacity: 0; } }
  .won { box-shadow: 0 0 0 4px var(--accent), 0 0 44px color-mix(in srgb, var(--accent) 45%, transparent); } .lost { opacity: .4; scale: .985; }
  .loud { position: absolute; top: 8px; right: 8px; display: grid; place-items: center; width: 44px; height: 44px; min-height: 0; padding: 0; border-radius: 50%; background: #0009; color: #fff; } .loud[aria-pressed=true] { background: var(--accent); color: var(--on); } .loud :global(svg) { width: 20px; height: 20px; }
  .looks { grid-area: looks; align-self: end; display: grid; grid-template-columns: repeat(4, minmax(0, 120px)); gap: 8px; justify-self: start; width: 100%; } .looks .pic { width: 100%; min-width: 0; aspect-ratio: 16 / 9; min-height: 0; padding: 0; border-radius: calc(8px * var(--rs)); opacity: .7; } .looks [aria-pressed=true] { box-shadow: 0 0 0 3px var(--accent); opacity: 1; }
  :global([data-sfw][data-words]) :is(.vsname, .stands) { filter: blur(.5em); }
  .low .vswho, .low .vswho:not(:has(.face)) { display: flex; align-items: center; gap: 10px; min-height: 0 !important; height: 56px; } .low .vswords { flex: 1; } .low .face { width: 42px; height: 56px; border-radius: calc(8px * var(--rs)); } .low .vslogo { width: 84px; } .low .vsname { display: -webkit-box; overflow: hidden; font-size: 16px; line-height: 1.12; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; } .low .stands { overflow: hidden; font-size: 13px; text-overflow: ellipsis; white-space: nowrap; } .low .looks { flex: none; display: flex; align-self: center; gap: 6px; width: auto; } .low .looks .pic { width: clamp(40px, 3.6vw, 84px); height: 48px; aspect-ratio: auto; }
  @media (max-width: 760px) {
    .side { gap: 6px; padding: 6px; } .vswho, .vswho:not(:has(.face)) { display: flex; align-items: center; gap: 8px; } .vswords { flex: 1; } .face { width: 34px; height: 44px; border-radius: calc(8px * var(--rs)); } .vslogo { width: 54px; } .vsname { display: -webkit-box; overflow: hidden; font-size: 15px; line-height: 1.15; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; } .stands { overflow: hidden; font-size: 12px; text-overflow: ellipsis; white-space: nowrap; }
    .looks { flex: none; display: flex; gap: 4px; width: auto; } .looks .pic { width: 40px; height: 44px; aspect-ratio: auto; } .looks [aria-pressed=true] { box-shadow: 0 0 0 2px var(--accent); } .vsclip { aspect-ratio: auto; max-height: none; height: clamp(84px, calc((100svh - env(safe-area-inset-bottom) - var(--above, 230px) - 276px) / 2), 53vw); }
  }
  @media (hover: hover) { .side:has(.choose:hover) { box-shadow: 0 0 0 3px var(--accent); } .looks .pic:hover { opacity: 1; } } @media (hover: hover) and (min-width: 1080px) { kbd { display: inline; } :global(.tv) kbd { display: none; } }
  @media (prefers-reduced-motion: reduce) { .side, video { transition: none; } }
</style>
