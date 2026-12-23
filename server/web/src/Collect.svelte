<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { did } from './lib/collections.svelte'
  import { num } from './lib/format'
  import Icon from './Icon.svelte'
  /** Puts scenes in a collection: one that is there, or a new one by its name. */
  let { n, what, within = [], close, done }: { n: number; /** The scenes, or a question that finds them */ what: Record<string, unknown>; /** The collections a single scene is in: choosing one takes it out */ within?: number[]; close: () => void; done: () => void } = $props()
  let all = $state<Schemas['CollectionCard'][] | null>(null), typed = $state(''), wrong = $state(''), busy = $state(false), box = $state<HTMLDialogElement>(), field = $state<HTMLInputElement>()
  $effect(() => { box?.showModal(); field?.focus() })
  api.get<Schemas['CollectionCard'][]>('/collections').then(l => (all = l)).catch(e => (wrong = (e as Error).message))
  const word = $derived(n === 1 ? 'scene' : 'scenes'), name = $derived(typed.trim())
  // The last changed comes first: that is most often the one being filled.
  const hits = $derived((all ?? []).filter(k => k.name.toLowerCase().includes(name.toLowerCase())).sort((a, b) => b.updated_at - a.updated_at))
  const same = $derived(hits.find(k => k.name.toLowerCase() === name.toLowerCase()))
  async function run(f: () => Promise<void>) { if (busy) return; busy = true; wrong = ''; try { await f(); done() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  const make = () => run(async () => { const r = await api.post<Schemas['CollectionChanged']>('/collections', { name, ...what }); did(r.run, `Made ${name} with ${num(r.scenes)} ${r.scenes === 1 ? 'scene' : 'scenes'}`) })
  const choose = (k: Schemas['CollectionCard']) => run(async () => {
    const out = within.includes(k.id), r = await api.post<Schemas['CollectionChanged']>(`/collections/${k.id}/${out ? 'remove' : 'add'}`, what)
    did(r.run, !r.run ? `Already in ${k.name}` : out ? `Taken out of ${k.name}` : n === 1 ? `Added to ${k.name}` : `Added ${num(r.scenes)} ${r.scenes === 1 ? 'scene' : 'scenes'} to ${k.name}`)
  })
  function enter(e: KeyboardEvent) { if (e.key !== 'Enter' || e.isComposing || !name) return; e.preventDefault(); if (same) { if (!within.includes(same.id)) choose(same) } else if (all) make() }
</script>
<dialog id="edit" class="coll" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label="Add to a collection">
  <div class="ehead"><h2>Add {n === 1 ? 'this scene' : `${num(n)} ${word}`} to a collection</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    <div class="lookup"><input type="text" bind:this={field} aria-label="Find or name a collection" placeholder="Find one, or name a new one" autocomplete="off" maxlength="200" bind:value={typed} onkeydown={enter} /></div>
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
    <div class="kl">
      {#if name && all && !same}<button type="button" class="new" disabled={busy} onclick={make}><Icon name="plus" /><b>Make “{name}”</b></button>{/if}
      {#each hits as k (k.id)}{@const on = within.includes(k.id)}<button type="button" aria-pressed={within.length ? on : undefined} disabled={busy} onclick={() => choose(k)}><Icon name={on ? 'check' : 'collection'} /><b>{k.name}</b><small>{on ? 'In it. Tap to take it out' : `${num(k.scenes)} ${k.scenes === 1 ? 'scene' : 'scenes'}`}</small></button>{/each}
    </div>
    {#if all && !all.length && !name}<p class="hint2">There are no collections yet. Type a name to make the first one.</p>{/if}
  </div>
</dialog>
<style>
  .coll { height: auto; max-height: min(720px, 92dvh); }
  .kl { display: grid; gap: 6px; margin-top: 12px; }
  .kl button { display: flex; align-items: center; gap: 12px; min-height: 50px; padding: 6px 16px; border-radius: calc(12px * var(--rs)); background: var(--up); text-align: left; }
  .kl button:hover { background: var(--line); }
  .kl b { flex: 1; min-width: 0; font-weight: 600; overflow-wrap: anywhere; }
  .kl small { flex: none; color: var(--dim); }
  .kl .new { box-shadow: inset 0 0 0 1.5px var(--accent); }
  .kl :global(svg) { width: 20px; height: 20px; flex: none; }
  @media (max-width: 760px) { .coll { height: 100dvh; max-height: none; } }
</style>
