<script lang="ts">
  import { num } from './lib/format'
  import { begin, CHALLENGERS, dice, fits, order, type Mode, type One, type Run, type World } from './lib/matchups'
  import { GENDERS } from './lib/people'
  import { body } from './lib/people.svelte'
  import { peopleParts } from './lib/picked.svelte'
  import { everyone, whoSays, type Who } from './lib/who'
  import type { Kind } from './lib/versus'
  import Icon from './Icon.svelte'
  import Picture from './Picture.svelte'
  /** How the next two are chosen, and out of whom. What needs a choice first opens below the row. */
  let { kind, world, mode, who, high, whole, others, start, choose }: { /** The plugin's other pages, for where there is no room above */ others: { name: string; to: string; icon: string }[]; /** Best score of a quick round */ high: number; /** Where the whole ladder is */ whole: string; kind: Kind; world: World | null; mode: Mode; who: Who; start: (r: Run) => void; choose: (w: Who) => void } = $props()
  let open = $state<'' | 'who' | 'quick' | 'climb' | 'crown' | 'cup'>(''), words = $state(''), size = $state(8), luck = $state(0), king = $state<number>()
  const many = $derived({ performer: 'performers', studio: 'studios', tag: 'tags' }[kind]), one = $derived(kind === 'performer' ? 'performer' : kind)
  const MODES: [Mode, string, string][] = [['mixed', 'Mixed', 'mix'], ['new', 'New faces', 'fresh'], ['quick', 'Quick round', 'bolt'], ['climb', 'Climb', 'climb'], ['crown', 'Hold the crown', 'crown'], ['cup', 'Tournament', 'cup']]
  const parts = $derived(kind === 'performer' ? peopleParts().map(p => p.text).join(', ') : ''), narrowed = $derived(JSON.stringify(who) !== JSON.stringify(everyone()))
  const ranked = $derived(world && open && open !== 'who' ? order(world) : []), rung = $derived(new Map(world?.ladder.map((id, i) => [id, i + 1])))
  const says = (o: One) => (rung.has(o.id) ? `#${rung.get(o.id)}` : `New · ${num(o.scenes)} ${o.scenes === 1 ? 'scene' : 'scenes'}`)
  /** Who to suggest: who has no sure place yet and is likely known. Or by name. */
  const found = $derived.by(() => {
    if (!world) return []
    const q = words.trim().toLowerCase()
    if (q) return world.all.filter(o => o.name.toLowerCase().includes(q)).slice(0, 12)
    if (open === 'crown') return ranked.slice(0, 8).map(id => world.by.get(id)!)
    const v = (o: One) => (o.favorite ? 2 : 0) + (o.rating ? 1 : 0) + Math.log10(1 + o.scenes) - (world.picks.get(o.id) ?? 0) + dice(o.id, world.met.size)
    return [...world.all].sort((a, b) => v(b) - v(a)).slice(0, 8)
  })
  const crowned = $derived(world && open === 'crown' && world.all.length > 1 ? begin.crown(world, king != null && world.by.has(king) ? king : undefined) : null)
  const drawn = $derived(world && open === 'cup' && fits(world).length ? begin.cup(world, Math.min(size, fits(world).at(-1)!), luck) : null)
  const go = (r: Run) => { open = ''; words = ''; start(r) }
  function press(m: Mode) { words = ''; king = undefined; if (m === 'mixed' || m === 'new') go(begin[m]()); else open = open === m ? '' : m }
  let row = $state<HTMLElement>()
  // On a phone the row is wider than the screen: the mode that is on stays in view.
  $effect(() => { void mode; const e = row?.querySelector<HTMLElement>('[data-on]'); if (e && row) row.scrollTo({ left: e.offsetLeft - (row.clientWidth - e.offsetWidth) / 2, behavior: 'smooth' }) })
  const set = (w: Partial<Who>) => choose({ ...who, ...w })
  const BASES: [Who['base'], string][] = [['all', 'Everyone'], ['loved', 'Favourites'], ['others', 'Not favourites'], ['rated', 'Rated'], ['unrated', 'Not rated']]
</script>

{#snippet face(id: number)}{@const o = world!.by.get(id)}{#if o}<span class="tiny" title={o.name}>{#if o.picture}<Picture hash={o.picture} sizes="48px" />{/if}</span>{/if}{/snippet}
{#snippet people(pick: (o: One) => void, chosen?: number)}
  <label class="find1"><Icon name="search" /><input type="search" bind:value={words} placeholder="Find a {one}" aria-label="Find a {one}" /></label>
  <div class="faces">{#each found as o (o.id)}<button aria-pressed={chosen == null ? undefined : chosen === o.id} onclick={() => pick(o)}><span class="tiny">{#if o.picture}<Picture hash={o.picture} sizes="48px" />{/if}</span><span><b class="who1">{o.name}</b><small>{says(o)}</small></span></button>{:else}<p>Nobody by that name{narrowed ? ' among those you chose' : ''}.</p>{/each}</div>
{/snippet}
{#snippet opts(label: string, of: [string, string][], now: string, put: (v: string) => void)}<div class="opt"><span>{label}</span><div role="group" aria-label={label}>{#each of as [v, t] (v)}<button class="tab" aria-pressed={now === v} onclick={() => put(v)}>{t}</button>{/each}</div></div>{/snippet}

<div class="modes" bind:this={row} role="group" aria-label="How to choose">
  <button class="tab" aria-pressed={narrowed} aria-expanded={open === 'who'} onclick={() => (open = open === 'who' ? '' : 'who')}><Icon name="filter" />{whoSays(who)}</button><span class="line"></span>
  {#each MODES as [m, t, i] (m)}<button class="tab" aria-pressed={mode === m} data-on={mode === m || undefined} aria-expanded={m === 'mixed' || m === 'new' ? undefined : open === m} disabled={!world} onclick={() => press(m)}><Icon name={i} />{t}</button>{/each}
  <span class="line"></span><a class="tab" href={whole}><Icon name="ladder" />Ladder</a>{#each others as o (o.to)}<a class="tab vsother" href={o.to}><Icon name={o.icon} />{o.name}</a>{/each}
</div>
{#if open}<section class="setup" aria-label={open === 'who' ? 'Who comes up' : MODES.find(m => m[0] === open)![1]}>
  {#if open === 'who'}
    <h3>Who comes up <button class="x1" aria-label="Close" onclick={() => (open = '')}><Icon name="close" /></button></h3>
    {@render opts('Show', BASES, who.base, v => set({ base: v as Who['base'] }))}
    {#if kind === 'performer'}{@render opts('Gender', [['', 'Any'], ...GENDERS.map(([g, t]) => [g, t] as [string, string])], who.gender, v => set({ gender: v }))}{/if}
    {@render opts('Scenes', [['1', 'Any number'], ['3', '3 or more'], ['10', '10 or more'], ['25', '25 or more']], String(who.scenes), v => set({ scenes: +v }))}
    {#if kind === 'performer'}<div class="opt"><span>More</span><div>
      {#if who.as}<button class="tab" aria-pressed="true" onclick={() => set({ as: null })}><span class="who1">{who.as.words}</span><Icon name="close" /></button>{/if}
      {#if parts && parts !== who.as?.words}<button class="tab" aria-pressed="false" onclick={() => set({ as: { words: parts, body: body() } })}>Use my filters from Performers: <span class="who1">{parts}</span></button>{/if}
      {#if !parts && !who.as}<p>For tags, age, studio and all else: choose filters on <a href="#/performers">Performers</a>, and use the same ones here.</p>{/if}
    </div></div>{/if}
    <p role="status">{world ? `${num(world.all.length)} ${many} can come up` : 'Counting…'}{#if narrowed}<button class="lnk again" onclick={() => choose(everyone())}>Everyone again</button>{/if}</p>
  {:else if open === 'quick'}
    <h3><span><Icon name="bolt" />Quick round</span> <button class="x1" aria-label="Close" onclick={() => (open = '')}><Icon name="close" /></button></h3><p>As many picks as you can in 60 seconds, for points. Picks within 4 seconds of each other build a combo, up to four times the points. Every pick counts for the ladder as always.</p>
    <div class="row1"><button class="do main" onclick={() => go(begin.quick())}>Start</button>{#if high}<span class="high1"><Icon name="cup" />Your best: {num(high)}</span>{/if}</div>
  {:else if open === 'climb'}
    <h3><span><Icon name="climb" />Climb</span> <button class="x1" aria-label="Close" onclick={() => (open = '')}><Icon name="close" /></button></h3><p>Choose one. A few picks against others on your ladder find their place.</p>
    {@render people(o => go(begin.climb(world!, o.id)))}
  {:else if open === 'crown'}
    <h3><span><Icon name="crown" />Hold the crown</span> <button class="x1" aria-label="Close" onclick={() => (open = '')}><Icon name="close" /></button></h3><p>One has the crown and meets {CHALLENGERS} others, the most dangerous last. Who wins takes it.</p>
    {#if crowned}<div class="row1"><button class="do main" onclick={() => go(crowned)}>Start with <span class="who1">{world!.by.get(crowned.id)?.name}</span></button><span class="line1">{#each crowned.left as id (id)}{@render face(id)}{/each}</span></div>{@render people(o => (king = o.id), crowned.id)}{:else}<p>There are too few {many} for this. Let more come up.</p>{/if}
  {:else}
    <h3><span><Icon name="cup" />Tournament</span> <button class="x1" aria-label="Close" onclick={() => (open = '')}><Icon name="close" /></button></h3><p>Who loses is out, until one is left. What you picked before isn’t asked again, except in the final.</p>
    {#if drawn}{@render opts('Size', fits(world!).map(n => [String(n), String(n)]), String(drawn.size), v => (size = +v))}{@render opts('Who', [['', 'Your best'], ['x', 'Anyone']], luck ? 'x' : '', v => (luck = v ? luck + 1 + world!.met.size : 0))}
      <div class="row1"><button class="do main" onclick={() => go(drawn)}>Start</button><span class="line1">{#each drawn.order as id (id)}{@render face(id)}{/each}</span></div>{:else}<p>There are too few {many} for this. Let more come up.</p>{/if}
  {/if}
</section>{/if}

<style>
  .vsother { display: none; } @media (max-width: 760px), (max-height: 960px) { .modes .vsother { display: inline-flex; } } .again { margin-left: 12px; } .modes { position: relative; display: flex; align-items: center; gap: 6px; margin-bottom: 14px; overflow-x: auto; scrollbar-width: none; } .line { flex: none; width: 1px; height: 24px; margin: 0 6px; background: var(--line); }
  .tab { flex: none; display: inline-flex; align-items: center; gap: 8px; max-width: 100%; min-height: 44px; padding: 0 14px; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font-size: 15px; font-weight: 570; } .tab[aria-pressed=true] { background: var(--accent); color: var(--on); } .tab :global(svg) { flex: none; width: 17px; height: 17px; } .tab:disabled { opacity: .5; }
  .setup { display: grid; gap: 12px; margin-bottom: 16px; padding: 14px 16px 16px; border-radius: calc(18px * var(--rs)); background: var(--pane); } h3 { display: flex; align-items: center; justify-content: space-between; margin: 0; font-size: 18px; } p { margin: 0; color: var(--dim); font-size: 14px; } p a { color: var(--accent); } .x1 { display: grid; place-items: center; width: 44px; height: 44px; margin: -8px -10px -8px 0; } .x1 :global(svg) { width: 20px; height: 20px; }
  .opt { display: grid; grid-template-columns: 76px minmax(0, 1fr); align-items: baseline; gap: 8px; } .opt > span { color: var(--dim); font-size: 14px; } .opt > div { display: flex; flex-wrap: wrap; gap: 6px; } .opt .tab { min-height: 40px; padding: 6px 12px; text-align: left; }
  .find1 { display: flex; align-items: center; gap: 8px; max-width: 420px; padding: 0 12px; border-radius: calc(12px * var(--rs)); background: var(--up); } .find1 :global(svg) { flex: none; width: 18px; height: 18px; color: var(--dim); } .find1 input { flex: 1; min-width: 0; height: 44px; border: 0; background: none; color: var(--ink); font-size: 16px; }
  .faces { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 210px), 1fr)); gap: 6px; } .faces button { display: flex; align-items: center; gap: 10px; min-width: 0; padding: 6px; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); text-align: left; } .faces button > span:last-child { min-width: 0; } .faces b { display: block; overflow: hidden; font-size: 15px; font-weight: 620; text-overflow: ellipsis; white-space: nowrap; } .faces small { color: var(--dim); font-size: 13px; } .faces [aria-pressed=true] { box-shadow: 0 0 0 3px var(--accent); }
  .tiny { position: relative; flex: none; width: 36px; height: 46px; overflow: hidden; border-radius: calc(8px * var(--rs)); background: var(--bg2); } .tiny :global(img) { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; object-position: 50% 15%; }
  .row1 { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; } .row1 .do { min-height: 46px; } .line1 { display: flex; flex-wrap: wrap; gap: 4px; } .high1 { display: inline-flex; align-items: center; gap: 6px; color: var(--accent3); font-weight: 650; } h3 > span { display: inline-flex; align-items: center; gap: 8px; } h3 > span :global(svg) { color: var(--accent); } .modes .tab :global(svg) { transition: transform .25s cubic-bezier(.2,1.8,.4,1); } .modes .tab[data-on] :global(svg) { transform: scale(1.18) rotate(-6deg); }
  @media (hover: hover) { .tab:hover:not(:disabled, [aria-pressed=true]), .faces button:hover { background: color-mix(in srgb, var(--ink) 16%, var(--up)); } }
  @media (max-width: 760px) { .modes { margin: 0 -12px 8px; padding: 0 12px; } .opt { grid-template-columns: 1fr; gap: 4px; } .setup { padding: 12px; } }
  :global([data-sfw][data-words]) .who1 { filter: blur(.5em); }
</style>
