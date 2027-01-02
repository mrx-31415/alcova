<script lang="ts">
  import { tick } from 'svelte'
  import { api, only } from './lib/api'
  import { app } from './lib/state.svelte'
  import { current, prepare, type Page, type Saved } from './lib/saved'
  import Icon from './Icon.svelte'
  import { moods, some } from './lib/moods.svelte'

  let { page }: { page: Page } = $props()
  let rows = $state.raw<Saved[]>([]), open = $state(false), busy = $state(false), error = $state('')
  let mode = $state<'list' | 'Save' | 'Rename' | 'Update' | 'Delete'>('list')
  let cancel = $state<HTMLButtonElement>()
  let selected = $state.raw<Saved>(), name = $state(''), input = $state<HTMLInputElement>(), toggle = $state<HTMLButtonElement>()
  let active = $state.raw<{ id: number; query: string }>()
  const applied = $derived(rows.find(r => r.id === active?.id))
  const changed = $derived(applied && active?.query !== JSON.stringify(current(page).query))

  async function load() {
    busy = true
    try { rows = (await api.get<Saved[]>('/me/filters')).filter(r => r.page === page) }
    catch (e) { error = (e as Error).message }
    finally { busy = false }
  }
  function reset() { mode = 'list'; selected = undefined; error = ''; name = '' }
  function expand() {
    reset(); open = !open
    if (open) void load()
  }
  async function edit(action: Exclude<typeof mode, 'list'>, row?: Saved) {
    error = ''; selected = row; mode = action; open = true
    name = action === 'Rename' ? row!.name : ''
    await tick()
    if (only.looking) return
    if (input) { input.focus(); input.select() }
    else cancel?.focus()
  }
  function mark(row: Saved) { active = { id: row.id, query: JSON.stringify(current(page).query) } }
  async function apply(row: Saved) {
    busy = true; error = ''
    const here = app.page
    try {
      const show = await prepare(row)
      if (app.page !== here || !toggle?.isConnected) return
      show(); mark(row); reset(); open = false; app.panel = false
      scrollTo(0, 0)
      busy = false
      await tick()
      if (matchMedia('(min-width:1080px)').matches) toggle.focus({ preventScroll: true })
      else document.getElementById(matchMedia('(max-width:760px)').matches ? 'dfilter' : 'filter')?.focus({ preventScroll: true })
    } catch (e) { error = (e as Error).message }
    finally { busy = false }
  }
  async function submit(e: SubmitEvent) {
    e.preventDefault()
    if (busy || mode === 'list') return
    busy = true; error = ''
    try {
      if (mode === 'Delete') {
        await api.delete('/me/filters/' + selected!.id)
        if (active?.id === selected!.id) active = undefined
      } else {
        const data = mode === 'Rename' ? {} : current(page)
        const row = await api.post<Saved>('/me/filters', { page, id: selected?.id, create_only: !selected, name: mode === 'Update' ? selected!.name : name.trim(), ...data })
        if (mode !== 'Rename') mark(row)
      }
      reset(); await load()
      await tick(); toggle?.focus()
    } catch (e) { error = (e as Error).message; input?.focus() }
    finally { busy = false }
  }
  function escape(e: KeyboardEvent) {
    if (e.key === 'Escape' && open && !busy) {
      e.stopPropagation(); reset(); open = false; toggle?.focus()
    }
  }
</script>


<div class="saved" onkeydowncapture={escape} role="group" aria-label="Saved filters">
  <div class="savedRow">
    <button class="toggle" bind:this={toggle} aria-label="Saved filters" aria-expanded={open} disabled={busy} onclick={expand}>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v17l-6-4-6 4Z" /></svg>
      <span class:word={!!applied}>{applied?.name ?? 'Saved filters'}</span>
      {#if changed}<small>Edited</small>{/if}
      <svg viewBox="0 0 24 24" class:up={open} aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>
    </button>
    <button class="new" aria-label="Save current filter" title="Save current filter" disabled={busy} onclick={() => edit('Save')}><Icon name="plus" />Save</button>
  </div>
  {#if page === 'scenes' && !moods.panel && some(app.scenes)}<button class="asmood" onclick={() => moods.from(app.scenes)}><Icon name="mood" />Save as mood</button>{/if}
  {#if open}
    {#if mode !== 'list'}
      <form onsubmit={submit}>
        {#if mode === 'Save' || mode === 'Rename'}
          <label>{mode === 'Save' ? 'Save current filter' : 'Rename filter'}
            <input class="word" bind:this={input} bind:value={name} maxlength="60" aria-label="Filter name" placeholder="Filter name" autocomplete="off" required />
          </label>
          {#if mode === 'Save'}<p>Includes your search and sort order.</p>{/if}
        {:else}
          <p>{mode === 'Update' ? 'Replace' : 'Delete'} “<b class="word">{selected?.name}</b>”{mode === 'Update' ? ' with the current filter?' : '?'}</p>
        {/if}
        <div class="actions">
          <button type="button" bind:this={cancel} disabled={busy} onclick={() => { reset(); void load() }}>Cancel</button>
          <button class="primary" class:danger={mode === 'Delete'} disabled={busy || ((mode === 'Save' || mode === 'Rename') && !name.trim())}>{mode}</button>
        </div>
      </form>
    {:else if busy && !rows.length}
      <p role="status">Loading…</p>
    {:else if !rows.length && !error}
      <p>Save a filter to use it again on any device.</p>
    {:else}
      <div class="list">
        {#each rows as row (row.id)}
          <div class="savedRow">
            <button class="apply" disabled={busy} aria-pressed={applied?.id === row.id && !changed} onclick={() => apply(row)}><span class="word">{row.name}</span>{#if applied?.id === row.id && !changed}<Icon name="check" />{/if}</button>
            <button class="manage" disabled={busy} aria-label="Manage {row.name}" aria-expanded={selected === row} onclick={() => selected = selected === row ? undefined : row}>•••</button>
          </div>
          {#if selected === row}
            <div class="actions">
              <button onclick={() => edit('Rename', row)}>Rename</button>
              <button onclick={() => edit('Update', row)}>Update</button>
              <button class="danger" onclick={() => edit('Delete', row)}>Delete</button>
            </div>
          {/if}
        {/each}
      </div>
    {/if}
    {#if error}<p role="alert">{error}</p>{/if}
  {/if}
</div>

<style>
  .saved{font-size:14px;margin:4px 0 10px;border:1px solid var(--line);border-radius:calc(14px * var(--rs));background:var(--pane)}
  .savedRow,.actions,button{display:flex;align-items:center}
  button{gap:6px;min-height:42px;padding:0 10px;font-weight:550;border-radius:calc(11px * var(--rs))}
  button:hover,.manage[aria-expanded=true]{background:var(--up)}
  button:disabled{opacity:.55}
  button :global(svg){width:17px;height:17px}
  .toggle,.apply{flex:1;text-align:left}
  .toggle span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
  .toggle svg:first-child,.new,.apply[aria-pressed=true],small{color:var(--accent)}
  .toggle svg:last-child{width:14px;margin-left:auto;color:var(--dim)}
  .up{transform:rotate(180deg)}
  .new{flex:none;gap:2px}
  .asmood{width:100%;border-top:1px solid var(--line)}
  .manage{color:var(--dim);min-width:42px;justify-content:center}
  .list{border-top:1px solid var(--line);max-height:min(34vh,320px);overflow:auto;padding:3px}
  .apply span,p{overflow-wrap:anywhere}
  .list .actions{border-radius:calc(10px * var(--rs));background:var(--up);justify-content:space-around}
  .actions{justify-content:flex-end;gap:2px}
  .actions button{padding:0 9px;font-size:14px}
  form{padding:10px;border-top:1px solid var(--line)}
  label{font-weight:600}
  input{display:block;width:100%;margin-top:7px;background:var(--up);border:0;border-radius:calc(10px * var(--rs));padding:10px;font-weight:400}
  p{color:var(--dim);padding:4px 12px 12px}
  form p{padding:6px 0 10px}
  form .actions{margin-top:6px}
  .danger,[role=alert]{color:var(--bad)}
  .actions .primary{background:var(--accent);color:var(--on);padding:0 16px}
  .actions .primary:hover{background:var(--accent);filter:brightness(1.07)}
  .actions .primary.danger{background:var(--bad);color:var(--on)}
</style>
