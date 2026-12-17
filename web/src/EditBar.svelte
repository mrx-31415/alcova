<script lang="ts">
  import { api, type Kind, type Selection } from './api'
  let { selection, count, total, query, all, clear, close, edited }: { selection: Selection; count: number; total: number; query: object; all: () => void; clear: () => void; close: () => void; edited: () => void } = $props()
  type Hit = { kind: Kind; id: number; name: string; count: number }
  type Field = 'add_tags' | 'remove_tags' | 'add_performers' | 'remove_performers'
  const opposite: Record<Field, Field> = { add_tags: 'remove_tags', remove_tags: 'add_tags', add_performers: 'remove_performers', remove_performers: 'add_performers' }
  let field = $state<Field>('add_tags'), text = $state(''), hits = $state.raw<Hit[]>([]), chosen = $state.raw<Hit>(), busy = $state(false), error = $state(''), timer = 0, ask = 0
  let done = $state.raw<{ text: string; undo?: { ids: number[]; field: Field; id: number } }>()
  const kind = $derived<Kind>(field.endsWith('tags') ? 'tags' : 'performers'), adding = $derived(field.startsWith('add'))
  const scenes = (n: number) => `${n.toLocaleString()} ${n === 1 ? 'scene' : 'scenes'}`

  function typed() {
    clearTimeout(timer); chosen = undefined
    const mine = ++ask, t = text.trim()
    if (!t) { hits = []; return }
    timer = window.setTimeout(async () => { const r = await api<Hit[]>('/suggest?q=' + encodeURIComponent(t)).catch(() => []); if (mine === ask) hits = r.filter(h => h.kind === kind) }, 100)
  }
  function choose(h: Hit) { ask++; chosen = h; text = h.name; hits = [] }
  async function send(body: object, f: Field, id: number, name: string, undoing = false) {
    busy = true; error = ''
    const t = performance.now()
    try {
      const r = await api<{ matched: number; changed: number[] }>('/scenes/edit', { ...body, [f]: [id] }), n = r.changed.length, same = r.matched - n
      const what = undoing ? 'Undone on' : `${f.startsWith('add') ? 'Added' : 'Removed'} ${name} ${f.startsWith('add') ? 'to' : 'from'}`
      done = { text: `${what} ${scenes(n)} in ${((performance.now() - t) / 1000).toFixed(1)} s${same && !undoing ? `. ${same.toLocaleString()} needed no change` : ''}`, undo: n && !undoing ? { ids: r.changed, field: opposite[f], id } : undefined }
      edited()
    } catch (e) { error = (e as Error).message } finally { busy = false }
  }
  const apply = () => { if (chosen && count) send(selection.all ? { query, except: [...selection.ids] } : { ids: [...selection.ids] }, field, chosen.id, chosen.name) }
</script>

<div class="edit" role="toolbar" aria-label="Edit selected scenes">
  <strong class="num">{count.toLocaleString()} selected</strong>
  <button onclick={all} disabled={count === total}>Select all {total.toLocaleString()}</button>
  <button onclick={clear} disabled={!count}>Clear</button>
  <select aria-label="Change" bind:value={field} onchange={() => { text = ''; chosen = undefined; hits = [] }}><option value="add_tags">Add tag</option><option value="remove_tags">Remove tag</option><option value="add_performers">Add performer</option><option value="remove_performers">Remove performer</option></select>
  <span class="find">
    <input type="search" aria-label={kind === 'tags' ? 'Tag' : 'Performer'} placeholder={kind === 'tags' ? 'Find a tag' : 'Find a performer'} bind:value={text} oninput={typed} onkeydown={e => { if (e.key === 'Enter') { if (chosen) apply(); else if (hits[0]) choose(hits[0]) } }}>
    {#if hits.length}<span class="hits">{#each hits as h (h.id)}<button class="plain" onclick={() => choose(h)}>{h.name}<span class="dim num">{h.count.toLocaleString()}</span></button>{/each}</span>{/if}
  </span>
  <button class="on go" disabled={!chosen || !count || busy} onclick={apply}>{busy ? 'Saving…' : `${adding ? 'Add to' : 'Remove from'} ${scenes(count)}`}</button>
  <button onclick={close}>Done</button>
  {#if error}<span class="bad" role="alert">Nothing was changed: {error}</span>
  {:else if done}<span class="dim" role="status">{done.text}</span>{#if done.undo}{@const u = done.undo}<button disabled={busy} onclick={() => send({ ids: u.ids }, u.field, u.id, '', true)}>Undo</button>{/if}{/if}
</div>

<style>
  .edit { display:flex; flex-wrap:wrap; gap:8px; align-items:center; padding:8px 12px; border-top:1px solid var(--line); background:var(--panel) } .find { position:relative; flex:0 1 240px } input { width:100% } button:disabled { opacity:.5; cursor:default } .bad { color:var(--bad) }
  .hits { position:absolute; z-index:5; bottom:100%; left:0; min-width:100%; width:max-content; max-width:90vw; margin-bottom:4px; padding:4px; display:flex; flex-direction:column; background:var(--raised); border:1px solid var(--line); border-radius:8px } .hits button { display:flex; justify-content:space-between; gap:16px }
</style>
