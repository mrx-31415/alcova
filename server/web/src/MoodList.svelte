<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import type { Chip } from './lib/filter'
  import { KINDS } from './lib/mood'
  import Icon from './Icon.svelte'
  /** One of a mood's two lists: what is in it, and a field that finds tags, performers and studios. */
  let { label, says, chips, not, taken, change }: { label: string; says: string; chips: Chip[]; /** This list leaves out */ not: boolean; /** In either list */ taken: Chip[]; change: (l: Chip[]) => void } = $props()
  const KIND = { tags: 'Tag', performers: 'Performer', studio: 'Studio' } as const
  type Hit = Chip & { also?: string | null }
  let typed = $state(''), hits = $state.raw<Hit[]>([]), asked = $state(''), turn = 0, wait = 0, input = $state<HTMLInputElement>()
  const key = (c: Chip) => c.kind + ':' + c.id, left = $derived(hits.filter(h => !taken.some(t => key(t) === key(h))))
  function look() {
    clearTimeout(wait)
    const q = typed.trim(), me = ++turn
    if (!q) { hits = []; asked = ''; return }
    // The whole library: what the mood that is on now leaves out can be wanted in this one.
    wait = window.setTimeout(async () => {
      try {
        const r = await api.get<Schemas['Hits']>('/search?limit=5&q=' + encodeURIComponent(q), { whole: true })
        if (me !== turn) return
        const of = { tags: r.tags, performers: r.performers, studio: r.studios }
        hits = KINDS.flatMap(kind => of[kind].map(h => ({ kind, id: h.id, name: h.name, not, also: h.also }))); asked = q
      } catch { if (me === turn) { hits = []; asked = '' } }
    }, 100)
  }
  function add(h: Hit) { change([...chips, { kind: h.kind, id: h.id, name: h.name, not }]); typed = ''; hits = []; asked = ''; turn++; input?.focus() }
</script>
<div class="set1 tall mlist"><div><h3>{label}</h3><p>{says}</p></div>
  {#if chips.length}<ul class="chips" aria-label={label}>{#each chips as c (key(c))}<li class="chip"><span class="word">{c.name}</span><button type="button" aria-label="Remove {c.name}" onclick={() => change(chips.filter(x => x !== c))}><Icon name="close" /></button></li>{/each}</ul>{/if}
  <div class="tpick"><input type="text" bind:this={input} bind:value={typed} oninput={look} aria-label="{label}: find a tag, performer or studio" placeholder="Find a tag, performer or studio" autocomplete="off"
    onkeydown={e => { if (e.key === 'Enter') { e.preventDefault(); if (left[0] && asked === typed.trim()) add(left[0]) } else if (e.key === 'Escape' && typed) { e.stopPropagation(); typed = ''; look() } }} />
    {#if asked}<div class="sug">{#each left as h (key(h))}<button type="button" onclick={() => add(h)}>{h.name}<i>{KIND[h.kind as keyof typeof KIND]}{h.also ? `, also ${h.also}` : ''}</i></button>{:else}<small class="hint2">Nothing else has that name</small>{/each}</div>{/if}</div>
</div>

<style>
  .chips { order: 0; list-style: none; margin: 0; padding: 0; flex: none; } .chip { padding-left: 13px; } .chip span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chip button { display: grid; place-items: center; width: 34px; padding: 0; flex: none; } .chip :global(svg) { width: 15px; height: 15px; }
  .tpick { width: 100%; } .tpick input { height: 44px; padding: 0 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font-size: 16px; }
</style>
