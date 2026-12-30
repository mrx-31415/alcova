<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { day, num } from './lib/format'
  import Icon from './Icon.svelte'
  import Photo from './Photo.svelte'
  /** Performers who are probably here twice, two at a time: choose who stays and make one of them, or say that they aren't the same. */
  let { total = $bindable(null) }: { total: number | null } = $props()
  type Pair = Schemas['Double']
  const PAGE = 20
  const WHY: Record<Schemas['DoubleWhy'], string> = { entry: 'The same person at a database', birthday: 'The same name and birthday', name: 'The same name, and only one birthday is known' }
  let got = $state.raw<Schemas['Doubles'] | null>(null), wrong = $state(''), busy = $state(false), chosen = $state<Record<string, number>>({})
  let did = $state<{ said: string; undo: () => Promise<unknown> } | null>(null)
  const key = (p: Pair) => p.people.map(x => x.id).sort((a, b) => a - b).join('-')
  const stays = (p: Pair) => p.people.find(x => x.id === (chosen[key(p)] ?? p.into))!
  const goes = (p: Pair) => p.people.find(x => x.id !== stays(p).id)!
  const scenes = (n: number) => `${num(n)} ${n === 1 ? 'scene' : 'scenes'}`
  async function read(more = false) {
    const from = more ? got?.pairs.length ?? 0 : 0, r = await api.get<Schemas['Doubles']>(`/performers/doubles?offset=${from}&limit=${more ? PAGE : Math.min(100, Math.max(PAGE, got?.pairs.length ?? 0))}`)
    got = more && got ? { ...r, pairs: [...got.pairs, ...r.pairs] } : r; total = r.total
  }
  /** Does something, then shows what is left. What was done is said after that, as a shorter list moves the page, and Undo with it. */
  async function act(what: () => Promise<typeof did>) { busy = true; wrong = ''; try { const it = await what(); try { await read() } finally { did = it } } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  $effect(() => untrack(() => { act(async () => null) }))
  const merge = (p: Pair) => act(async () => {
    const one = stays(p), { run } = await api.post<Schemas['PerformersMerged']>('/performers/merge', { into: one.id, performers: [goes(p).id] })
    return { said: `“${one.name}” is one performer now`, undo: () => api.post(`/runs/${run}/undo`, {}) }
  })
  const leave = (p: Pair) => act(async () => {
    const performers = p.people.map(x => x.id)
    await api.post('/performers/doubles/leave', { performers, leave: true })
    return { said: `“${p.people[0].name}” and “${p.people[1].name}” stay two performers`, undo: () => api.post('/performers/doubles/leave', { performers, leave: false }) }
  })
  const back = () => act(async () => { await api.post('/performers/doubles/leave', { leave: false }); return null })
</script>
<p class="mock du-lead">Performers who are probably in your library twice. Choose who stays: they get the scenes, names, links and missing details of the other. You can undo it.</p>
{#if did}<div class="strip du-said" role="status"><span>{did.said}</span><button class="do" disabled={busy} onclick={() => { const { undo } = did!; act(async () => { await undo(); return null }) }}>Undo</button><button class="ex" aria-label="Close" onclick={() => (did = null)}><Icon name="x" /></button></div>{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if got && !got.total && !busy}<p class="du-none" role="status"><Icon name="check" />No performer is there twice.</p>{/if}
{#if got?.pairs.length}<div class="du-all">{#each got.pairs as p (key(p))}{@const one = stays(p)}
  <section class="du-pair" aria-label="{p.people[0].name} and {p.people[1].name}">
    <div class="du-top"><h2>{WHY[p.why]}</h2><button class="do" disabled={busy} onclick={() => leave(p)}>Not the same person</button></div>
    {#if p.together}<p class="du-both">They are together in {scenes(p.together)}, so they may be two people.</p>{/if}
    <div class="du-list">{#each p.people as x (x.id)}<article class:stays={x === one}>
      <a class="du-pic" href="#/performer/{x.id}" aria-label={x.name}><Photo name={x.name} hash={x.picture} sizes="(max-width: 560px) 45vw, 240px" /></a>
      <div class="du-who"><a class="du-name" href="#/performer/{x.id}">{x.name}</a>{#if x.disambiguation}<small>{x.disambiguation}</small>{/if}
        <span>{scenes(x.scenes)}</span><span>{x.birthdate ? `Born ${day(x.birthdate)}` : 'Birthday not known'}</span>
        {#if x.aliases.length}<small>Also {x.aliases.slice(0, 4).join(', ')}{x.aliases.length > 4 ? ` and ${num(x.aliases.length - 4)} more` : ''}</small>{/if}
        {#if x.services.length}<small>{#each x.services as s, i}{i ? ' · ' : ''}{#if s.page}<a href={s.page} target="_blank" rel="noreferrer">{s.name}</a>{:else}{s.name}{/if}{/each}</small>{/if}</div>
      <button class="do du-stay" aria-pressed={x === one} disabled={busy} onclick={() => (chosen[key(p)] = x.id)}>{#if x === one}<Icon name="check" />Stays{:else}Keep this one{/if}</button>
    </article>{/each}</div>
    <p class="du-one"><button class="do main" disabled={busy} onclick={() => merge(p)}>Make one performer</button><small>What “{one.name}” says already doesn’t change.</small></p>
  </section>{/each}</div>{/if}
{#if got && got.pairs.length < got.total}<button class="every" disabled={busy} onclick={() => act(async () => { await read(true); return did })}>Show more</button>{/if}
{#if got?.left}<p class="mock du-left">{num(got.left)} {got.left === 1 ? 'pair isn’t' : 'pairs aren’t'} the same person. <button class="lnk" disabled={busy} onclick={back}>Show {got.left === 1 ? 'it' : 'them'} again</button></p>{/if}
<style>
  .du-lead { max-width: 640px; margin: -4px 0 16px; }
  /* What was done far down the list is said where one is. A panel with the focus in it is lifted by making it relative, which would move this one away from the finger. */
  .du-said { position: sticky !important; top: 72px; z-index: 4; background: var(--bg2); box-shadow: 0 0 0 1px var(--line), 0 8px 24px #0006; }
  .du-none { display: flex; gap: 10px; align-items: center; color: var(--dim); }
  .du-none :global(svg) { width: 18px; height: 18px; color: #8fdfb0; }
  .du-all { display: grid; max-width: 1260px; grid-template-columns: repeat(auto-fill, minmax(min(100%, 460px), 1fr)); gap: 14px; }
  .du-pair { min-width: 0; padding: 14px 16px 16px; border-radius: calc(16px * var(--rs)); background: var(--up); }
  .du-pair .do:not(.main) { background: var(--bg2); }
  .du-pair .do:not(.main):hover { background: var(--ink); }
  .du-top { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 8px 16px; margin-bottom: 12px; }
  .du-top h2 { font-size: 16px; }
  .du-both { margin: 0 0 12px; font-weight: 550; }
  .du-list { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
  article { display: flex; flex-direction: column; gap: 10px; min-width: 0; padding: 10px; border-radius: calc(16px * var(--rs)); }
  article.stays { background: color-mix(in srgb, var(--accent) 14%, transparent); }
  .du-pic { display: block; aspect-ratio: 3 / 4; overflow: hidden; border-radius: calc(12px * var(--rs)); }
  .du-pic :global(.photo) { display: block; height: 100%; }
  .du-pic :global(img) { width: 100%; height: 100%; object-fit: cover; }
  .du-who { display: grid; gap: 3px; flex: 1; align-content: start; font-variant-numeric: tabular-nums; }
  .du-who small { color: var(--dim); overflow-wrap: anywhere; }
  .du-who small a { color: inherit; text-decoration: underline; }
  .du-name { font-weight: 600; overflow-wrap: anywhere; }
  .du-stay { min-width: 0; padding: 0 8px; }
  .du-pair .du-stay[aria-pressed='true'], .du-pair .du-stay[aria-pressed='true']:hover { background: none; color: var(--ink); }
  .du-stay :global(svg) { color: var(--accent); }
  .du-one { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; margin-top: 14px; }
  .du-one small { flex: 1 1 200px; color: var(--dim); }
  .du-left { margin-top: 18px; }
  @media (max-width: 760px) { .du-pair { padding: 12px; } article { padding: 8px; } }
</style>
