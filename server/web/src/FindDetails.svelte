<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { Problem } from './lib/api'
  import { matchChanges, type DetailMatch, type Field } from './lib/find-details'
  import Icon from './Icon.svelte'
  import Lengths from './Lengths.svelte'

  let { available = true, wordsOnly = false, search, save, close }: {
    available?: boolean; search: (words: string) => Promise<DetailMatch[]>;
    wordsOnly?: boolean;
    save: (body: { match: number } & ReturnType<typeof matchChanges>) => Promise<void>; close: () => void
  } = $props()

  let box: HTMLDialogElement
  let words = $state(''), busy = $state(false), saving = $state(false), wrong = $state(''), notice = $state('')
  let matches = $state<DetailMatch[] | null>(null), match = $state<DetailMatch | null>(null)
  let fields = $state<Field[]>([]), picked = $state<boolean[][]>([])
  let sizes = $state<Record<string, string>>({})
  /** Every picture is loaded from the service, so only the first few are at once. */
  const FEW = 6
  let all = $state(false)
  let active = true
  const noKey = 'An administrator can add a database key in Settings under Metadata.'
  let missing = $state(false)
  const maySearch = $derived(available && !missing)
  const selected = $derived(matchChanges(fields, picked))

  onMount(() => {
    const dialog = box
    dialog.showModal()
    if (available) void look()
    return () => { active = false; dialog.close() }
  })

  async function focus(selector: string) {
    await tick()
    if (active) (box.querySelector<HTMLElement>(selector) ?? box.querySelector<HTMLElement>('.ex'))?.focus()
  }

  function show(next: Field[]) {
    picked = next.map(f => f.theirs.map(x => x.checked))
    fields = next
  }

  async function choose(m: DetailMatch) {
    const next = await m.compare()
    if (!active) return
    show(next)
    match = m; all = false
  }

  async function look() {
    if (busy || saving) return
    busy = true; wrong = notice = ''; matches = match = null; sizes = {}; show([])
    try {
      const ms = await search(words.trim())
      if (!active) return
      matches = ms
      if (ms.length === 1) await choose(ms[0])
    } catch (e) {
      if (e instanceof Problem && e.code === 'no_service') missing = true
      else wrong = (e as Error).message
    } finally { busy = false }
    if (match || matches?.length) void focus('.comparison input:not(:disabled), .cand button')
  }

  async function select(m: DetailMatch) {
    busy = true; wrong = ''
    try { await choose(m) } catch (e) { wrong = (e as Error).message } finally { busy = false }
    if (match) void focus('.comparison input:not(:disabled)')
  }

  /** The button is gone then, so the focus goes to the first picture it brought. */
  async function focusNext(i: number) {
    await tick()
    const to = box.querySelectorAll('.comparison section')[i]?.querySelectorAll<HTMLElement>('.many label')[FEW]
    to?.scrollIntoView({ block: 'nearest' }); (to?.querySelector<HTMLInputElement>('input:not(:disabled)') ?? box.querySelector<HTMLElement>('.comparison .many input:not(:disabled)'))?.focus()
  }

  function toggle(i: number, j: number, yes: boolean) {
    const group = fields[i].theirs[j].group
    if (yes && group) fields[i].theirs.forEach((x, k) => { if (x.group === group) picked[i][k] = false })
    picked[i][j] = yes
  }

  async function take() {
    if (!match || saving || !Object.keys(selected).length) return
    saving = true; wrong = notice = ''
    try {
      const next = await match.compare()
      if (!active) return
      if (JSON.stringify(fields) !== JSON.stringify(next)) {
        show(next)
        notice = 'The details changed while you were looking. Check them again.'
      } else {
        await save({ match: match.id, ...selected })
        if (active) close()
      }
    } catch (e) { wrong = (e as Error).message } finally { saving = false }
    if (notice) void focus('.comparison input:not(:disabled)')
  }
</script>

{#snippet image(src: string, label: string, size?: string)}
  <img {src} alt={label} onload={e => { const { naturalWidth, naturalHeight } = e.currentTarget as HTMLImageElement; sizes[src] = `${naturalWidth} × ${naturalHeight} px` }}
    onerror={() => { sizes[src] = 'Picture unavailable' }} class:broken={sizes[src] === 'Picture unavailable'} />
  <small>{sizes[src] ? (sizes[src] !== 'Picture unavailable' ? size ?? `${sizes[src]} preview` : sizes[src]) : 'Loading picture…'}</small>
{/snippet}

<dialog id="edit" aria-label="Find details" data-arrow-dialog bind:this={box} oncancel={e => { e.preventDefault(); if (!saving) close() }}>
  <div class="ehead"><h2>Find details</h2><button class="ex" aria-label="Close" onclick={close} disabled={saving}><Icon name="close" /></button></div>
  <div class="ebody">
    {#if maySearch}
      <form class="lookup" onsubmit={e => { e.preventDefault(); void look() }}>
        <input aria-label="Look up" placeholder={wordsOnly ? 'Other names' : 'Other words, or a link'} bind:value={words} maxlength="300" autocomplete="off" disabled={saving} />
        <button class="do" disabled={busy || saving}>Search</button>
      </form>
    {:else}<p class="mock">{noKey}</p>{/if}
    {#if busy}<p class="hint2" role="status">Looking…</p>{/if}
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
    {#if notice}<p class="hint2" role="status">{notice}</p>{/if}
    {#if match}
      {#if match.lengths}<div class="long"><Lengths ours={match.lengths[0]} theirs={match.lengths[1]} /></div>{/if}
      {#if fields.length}
        <div class="comparison">
          <div class="labels"><b>Yours</b><b>Theirs</b></div>
          {#each fields as f, i (f.key)}
            {@const many = f.picture && f.theirs.length > 1}
            <section aria-label={f.label}>
              <h3>{f.label}</h3>
              <div class="values" class:many>
                <div>{#each f.ours as x}{#if f.picture}{@render image(x, 'Your ' + f.label.toLowerCase())}{:else}<div>{x}</div>{/if}{:else}<span class="hint2">Empty</span>{/each}</div>
                <div>{#each many && !all ? f.theirs.slice(0, FEW) : f.theirs as x, j (j)}
                  <label>
                    <input type="checkbox" aria-label={many ? `${f.label} ${j + 1} of ${f.theirs.length}` : f.picture ? f.label : f.theirs.length === 1 && !f.keep ? f.label : `${f.label}: ${x.label}`}
                      checked={picked[i][j]} disabled={saving || (f.picture && (!sizes[x.label] || sizes[x.label] === 'Picture unavailable'))}
                      onchange={e => toggle(i, j, e.currentTarget.checked)}
                      onkeydown={e => { if (e.key === 'Enter') { e.preventDefault(); e.currentTarget.click() } }} />
                    <span>{#if f.picture}{@render image(x.label, `Their ${f.label.toLowerCase()}${many ? ` ${j + 1}` : ''}`, x.size)}{:else}{x.label}{#if f.mergeInto}<small>Merge with the existing tag</small>{/if}{/if}</span>
                  </label>
                {/each}</div>
              </div>
              {#if many && !all && f.theirs.length > FEW}<button class="do" onclick={() => { all = true; void focusNext(i) }}>Show all {f.theirs.length} pictures</button>{/if}
            </section>
          {/each}
        </div>
      {:else}<p class="hint2" role="status">Nothing differs.</p>{/if}
    {:else if matches?.length}
      <div class="cands">
        {#each matches as m (m.id)}
          <div class="cand" class:wordsOnly>
            {#if !wordsOnly}<span class="pic">{#if m.picture}<img src={m.picture} alt="" />{/if}</span>{/if}
            <div><b>{m.title}</b><small>{m.byline}</small><Lengths ours={m.lengths?.[0]} theirs={m.lengths?.[1]} /></div>
            <button class="do" aria-label={'Compare ' + m.title} disabled={busy} onclick={() => select(m)}>Compare</button>
          </div>
        {/each}
      </div>
    {:else if matches && !busy}<p class="hint2" role="status">{wordsOnly ? 'Nothing found. Try another name.' : 'Nothing found. Try other words, or paste a link.'}</p>{/if}
  </div>
  <div class="efoot">
    <button class="do" onclick={close} disabled={saving}>Cancel</button>
    {#if match && fields.length}<button class="do main" onclick={take} disabled={saving || !Object.keys(selected).length}>{saving ? 'Saving…' : selected.merge_into ? 'Merge and take changes' : 'Take changes'}</button>{/if}
  </div>
</dialog>

<style>
  .efoot { justify-content: flex-end }
  .lookup input { min-width: 0 }
  .cand > div { min-width: 0; overflow-wrap: anywhere }
  .cand.wordsOnly { grid-template-columns: minmax(0, 1fr) auto }
  .long { margin-top: 14px }
  .comparison { margin-top: 16px; overflow-wrap: anywhere }
  .labels, .values { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px }
  .labels { color: var(--dim) }
  section { border-top: 1px solid var(--line); padding: 10px 0 }
  h3 { margin: 0 0 6px; font-size: 15px }
  label { display: flex; align-items: flex-start; gap: 8px; min-height: 36px }
  label span { min-width: 0 }
  input[type=checkbox] { flex: none; width: 20px; height: 20px; margin: 2px 0; accent-color: var(--accent) }
  .values img { display: block; width: 100%; max-height: 240px; object-fit: contain; object-position: left }
  .values img.broken { display: none }
  /* Several to choose from get the whole width, below one's own. */
  .values.many { grid-template-columns: minmax(0, 1fr) }
  .values.many > div:first-child img { max-height: 160px }
  .values.many > div:last-child { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(150px, 45%), 1fr)); gap: 12px }
  .values.many label { flex-direction: column }
  .values.many label span { width: 100% }
  .values.many + .do { margin-top: 10px }
  small { display: block; color: var(--dim) }
</style>
