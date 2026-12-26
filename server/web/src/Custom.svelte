<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { app } from './lib/state.svelte'
  import { changed, link, shown, trouble, type Row, type Value } from './lib/values'
  import Icon from './Icon.svelte'
  /** The custom fields of a scene or performer, and changing them. */
  let { kind, id }: { kind: 'scene' | 'performer'; id: number } = $props()
  type Field = Schemas['CustomField']
  const LONG = 240, path = $derived(`/custom/${kind}/${id}`)
  let all = $state<Field[] | null>(null), every = $state(false), open = $state<string[]>([]), rows = $state<Row[] | null>(null), names = $state<string[]>([]), wrong = $state(''), busy = $state(false), done = $state<{ run: number | null; said: string } | null>(null), box = $state<HTMLDialogElement>()
  const seen = $derived(all?.filter(f => every || !f.hidden) ?? []), covered = $derived(all?.filter(f => f.hidden).length ?? 0)
  const known = (r: Row) => all?.find(f => f.field === r.was)
  async function read() { const p = path; try { const l = await api.get<Field[]>(p); if (p === path) all = l } catch { /* the page itself says what is wrong */ } }
  $effect(() => { void path; untrack(() => { all = null; done = null; open = []; every = false }) })
  $effect(() => { void path; void app.revision; untrack(read) })
  function edit() {
    wrong = ''; done = null
    rows = [...(all ?? []).map(f => ({ was: f.field, name: f.field, text: shown(f.value ?? null), old: f.value ?? null })), ...(all?.length ? [] : [{ was: '', name: '', text: '', old: null }])]
    api.get<Schemas['CustomName'][]>('/custom/' + kind).then(l => (names = l.map(n => n.field))).catch(() => {})
  }
  $effect(() => { if (rows && box && !box.open) box.showModal() })
  async function more() { rows!.push({ was: '', name: '', text: '', old: null }); await Promise.resolve(); requestAnimationFrame(() => [...(box?.querySelectorAll<HTMLInputElement>('.cname') ?? [])].at(-1)?.focus()) }
  async function save(e: Event) {
    e.preventDefault()
    if (busy || !rows) return
    wrong = trouble(rows)
    if (wrong) return
    const fields = changed(all ?? [], $state.snapshot(rows) as Row[])
    if (!Object.keys(fields).length) { rows = null; return }
    busy = true
    try { const r = await api.change<Schemas['CustomChanged']>(path, { fields }); all = r.fields; rows = null; if (r.run) done = { run: r.run, said: 'Saved' } } catch (e) { wrong = (e as Error).message } finally { busy = false }
  }
  async function undo() { const run = done?.run; if (!run) return; try { await api.post(`/runs/${run}/undo`, {}); done = { run: null, said: 'Put back as it was' }; read() } catch (e) { done = { run: null, said: (e as Error).message } } }
</script>
{#if all && (all.length || app.me?.can_edit)}<section class="custom">
  <div class="mhead"><h2>Custom fields <span class="n">{seen.length || ''}</span></h2>{#if app.me?.can_edit}<button class="do" onclick={edit}><Icon name={all.length ? 'pen' : 'plus'} />{all.length ? 'Edit fields' : 'Add a field'}</button>{/if}</div>
  {#if done}<div class="strip" role="status"><span>{done.said}</span>{#if done.run}<button class="do" onclick={undo}>Undo</button>{/if}<button class="ex" aria-label="Close" onclick={() => (done = null)}><Icon name="close" /></button></div>{/if}
  {#if seen.length}<dl>{#each seen as f (f.field)}{@const t = shown(f.value ?? null)}{@const u = link(f.value)}<div><dt title={f.label ? f.field : undefined}>{f.label ?? f.field}{#if f.about}<small>{f.about}</small>{/if}</dt><dd>{#if u}<a href={u} target="_blank" rel="noreferrer noopener">{u.replace(/^https?:\/\/(www\.)?/, '')}</a>{:else if t.length > LONG && !open.includes(f.field)}{t.slice(0, LONG)}… <button class="lnk" aria-label="Show all of {f.label ?? f.field}" onclick={() => open.push(f.field)}>Show all</button>{:else}{t || '–'}{/if}</dd></div>{/each}</dl>{/if}
  {#if covered}<button class="lnk" aria-expanded={every} onclick={() => (every = !every)}>{every ? 'Hide' : 'Show'} {covered} hidden</button>{/if}
</section>{/if}
{#if rows}<dialog id="edit" class="cedit" bind:this={box} oncancel={e => { e.preventDefault(); rows = null }} aria-label="Edit custom fields">
  <form onsubmit={save}>
    <div class="ehead"><h2>Custom fields</h2><button class="ex" type="button" aria-label="Close" onclick={() => (rows = null)}><Icon name="close" /></button></div>
    <div class="ebody">
      <datalist id="custom-names">{#each names.filter(n => !rows!.some(r => r.name === n)) as n (n)}<option value={n}></option>{/each}</datalist>
      {#each rows as r, i (r)}<div class="crow"><input class="cname" type="text" list={r.was ? undefined : 'custom-names'} maxlength="64" autocomplete="off" aria-label="Name of field {i + 1}" placeholder="Name" bind:value={r.name} />
        {#if r.text.length > 60 || r.text.includes('\n')}<textarea rows="4" aria-label="Value of {r.name || `field ${i + 1}`}" bind:value={r.text}></textarea>{:else}<input type="text" autocomplete="off" aria-label="Value of {r.name || `field ${i + 1}`}" placeholder="Value" bind:value={r.text} />{/if}
        <button class="ex" type="button" aria-label="Remove {r.name || `field ${i + 1}`}" onclick={() => rows!.splice(i, 1)}><Icon name="minus" /></button>{#if known(r)?.label || known(r)?.about}<small class="means">{[known(r)?.label, known(r)?.about].filter(Boolean).join(': ')}</small>{/if}</div>{/each}
      <button class="do" type="button" onclick={more}><Icon name="plus" />Another field</button>
      {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
    </div>
    <div class="efoot"><small>{#if app.me?.administrator}<a href="#/settings/fields/{kind}s" onclick={() => (rows = null)}>Manage all fields</a>{/if}</small><button class="do" type="button" onclick={() => (rows = null)}>Cancel</button><button class="do main" disabled={busy}>{busy ? 'Saving…' : 'Save'}</button></div>
  </form>
</dialog>{/if}
<style>
  dl { margin: 6px 0 0; display: grid; gap: 2px; }
  dl > div { display: grid; grid-template-columns: minmax(96px, 200px) minmax(0, 1fr); gap: 4px 18px; padding: 5px 0; }
  dt { color: var(--dim); overflow-wrap: anywhere; }
  dt small { display: block; font-size: 13px; }
  .means { grid-column: 1 / -1; color: var(--dim); margin-top: -4px; }
  .efoot a { color: var(--accent); text-decoration: underline; }
  dd { margin: 0; overflow-wrap: anywhere; white-space: pre-wrap; }
  .cedit { height: auto; max-height: min(760px, 92dvh); }
  form { display: contents; }
  .crow { display: grid; grid-template-columns: minmax(0, 2fr) minmax(0, 3fr) auto; gap: 8px; align-items: start; margin-bottom: 8px; }
  .crow :is(input, textarea) { width: 100%; min-height: 44px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); font: inherit; padding: 0 12px; }
  .crow textarea { padding: 10px 12px; resize: vertical; }
  .crow .ex { width: 44px; height: 44px; margin: 0; display: grid; place-items: center; }
  .ebody > .do { display: inline-flex; align-items: center; gap: 8px; }
  .ebody > .do :global(svg), .mhead :global(svg) { width: 18px; height: 18px; }
  @media (max-width: 760px) { dl > div { grid-template-columns: 1fr; gap: 0; padding: 6px 0; } .crow { grid-template-columns: minmax(0, 1fr) auto; padding-bottom: 8px; } .crow > :nth-child(2) { grid-area: 2 / 1; } .crow > .ex { grid-area: 1 / 2; } }
</style>
