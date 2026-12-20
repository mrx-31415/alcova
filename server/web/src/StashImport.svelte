<script lang="ts">
  import { tick } from 'svelte'
  import { linear } from 'svelte/easing'
  import { prefersReducedMotion, Tween } from 'svelte/motion'
  import { app } from './lib/state.svelte'
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import Folders from './Folders.svelte'
  import Icon from './Icon.svelte'

  type Choice = Schemas['StashChoice']
  let address = $state(''), key = $state(''), busy = $state(false), error = $state('')
  let preview = $state.raw<Schemas['StashPreview']>(), selected = $state.raw<Choice[]>([])
  let copied = $state(0), done = $state(false), heading: HTMLHeadingElement
  let details = $state(false), performers = $state(false), tags = $state(false)
  let result = $state<Schemas['StashResult']>()
  let folders = $state<(Schemas['Mapping'] & { enabled: boolean })[]>([])
  let browsing = $state(''), name = $state('Stash')
  const mapped = $derived(folders.filter(f => f.enabled))
  const library = $derived(mapped.length > 0 || details || performers || tags)
  const incomplete = $derived(mapped.length > 0 && (!name.trim() || mapped.some(f => !f.path.trim())))
  const phases = { check: 'Checking Stash scenes', add: 'Adding scenes', save: 'Saving metadata' }
  let request = $state(0)
  const progress = $derived(app.stash?.id === request ? app.stash : undefined)
  const count = new Tween(0, { easing: linear })
  let lastPhase = ''
  $effect(() => {
    const phase = progress?.phase ?? ''
    count.set(progress?.done ?? 0, { duration: prefersReducedMotion.current || lastPhase !== phase ? 0 : 280 })
    lastPhase = phase
  })
  const groups = [['scenes', 'Scenes'], ['markers', 'Moments']]
  const skipped = $derived(preview?.filters.filter(f => !f.query) ?? [])
  const ready = $derived((preview?.filters.length ?? 0) - skipped.length)
  const focus = async () => { await tick(); heading?.focus() }

  async function connect(e: SubmitEvent) {
    e.preventDefault()
    if (busy) return
    busy = true; error = ''
    try {
      preview = await api.post<Schemas['StashPreview']>('/stash/preview', { address: address.trim(), key })
      folders = preview.folders.map(source => ({ source, path: source, enabled: false }))
      selected = []; copied = 0
      await focus()
    } catch (e) { error = (e as Error).message; await focus() }
    finally { busy = false }
  }
  function choose(items: Choice[], on: boolean) {
    const rest = selected.filter(f => !items.includes(f))
    selected = on ? [...rest, ...items] : rest
  }
  function selectFolder(folder: typeof folders[number], enabled: boolean) {
    browsing = ''
    const wasCreating = mapped.length > 0
    folder.enabled = enabled
    if (wasCreating !== (mapped.length > 0)) details = performers = tags = enabled
  }
  async function copy() {
    busy = true; error = ''
    request = crypto.getRandomValues(new Uint32Array(1))[0]
    await focus()
    if (library && !result) {
      try {
        result = await api.post<Schemas['StashResult']>('/stash/import', { progress: request, connection: { address: address.trim(), key }, details, performers, tags,
          library: name.trim(), folders: mapped.map(({ source, path }) => ({ source, path })) })
        key = ''
      } catch (e) { error = (e as Error).message; busy = false; await focus(); return }
    }
    for (const row of selected) {
      if (!heading?.isConnected) return
      try {
        await api.post('/me/filters', { page: row.page, name: row.name, query: row.query, create_only: true })
        copied++
        choose([row], false)
        preview = { ...preview!, filters: preview!.filters.filter(f => f !== row) }
      } catch (e) { error = (e as Error).message; break }
    }
    busy = false
    if (!error) { done = true; preview = undefined; address = ''; key = '' }
    await focus()
  }
  function reset() {
    preview = undefined; done = false; error = ''; key = ''; selected = []; copied = 0
    folders = []; browsing = ''; name = 'Stash'
    details = performers = tags = false; result = undefined; void focus()
  }
</script>

<h2 tabindex="-1" bind:this={heading}>Import from Stash</h2>
<div class="steps" aria-label="Import progress">
  {#each ['Connect', 'Choose', 'Finish'] as step, i}
    {@const at = done ? 2 : preview ? 1 : 0}
    <span aria-current={at === i ? 'step' : undefined} class:past={at > i}><b>{#if at > i}<Icon name="check" />{:else}{i+1}{/if}</b>{step}</span>
  {/each}
</div>
{#if error}<p class="wrong" role="alert">{error}</p>{/if}
{#snippet tally(added: number, existing: number, left: number, live: boolean)}
  <div class="counts tally">
    <div><b>{num(added)}</b>{live ? 'New' : 'Added'}</div>
    <div><b>{num(existing)}</b>Existing</div>
    <div><b>{num(left)}</b>Skipped</div>
  </div>
{/snippet}
{#if result}
  {@const left = result.checked - result.matched - result.added}
  {@const complete = result.checked > 0 && result.matched === result.checked && !result.changed}
  <div class="sets"><div class="set1 tall">
    {#if complete}
      <h3 role="status" class="complete"><Icon name="check" />All Stash scenes are already in Alcova</h3>
    {:else if result.added}
      <h3 role="status">Added {num(result.added)} {result.added === 1 ? 'scene' : 'scenes'} to {name}</h3>
    {:else}
      <h3 role="status">{result.changed ? 'Updated ' + num(result.changed) + (result.changed === 1 ? ' scene' : ' scenes') : 'No scenes changed'}</h3>
    {/if}
    {@render tally(result.added, result.matched, left, false)}
    {#if left}
      <p>{mapped.length ? 'Skipped scenes had no clear match in the selected folders. Check the paths and scan existing folders for new files.' : 'Skipped scenes need a unique match by fingerprint, size and duration. Check that Stash has generated OS hashes.'}</p>
    {/if}
    {#if result.added}
      <p>Alcova is checking files and making previews in the background. <a href="#/settings/work">View progress</a></p>
    {/if}
    {#if result.added || left}<a href="#/settings/libraries">Open libraries</a>{/if}
    {#if result.run}<a href="#/changes/{result.run}">{mapped.length ? 'Review or undo metadata changes' : 'Review or undo this import'}</a>{/if}
  </div></div>
{/if}
{#if done}
  <div class="sets"><div class="set1 tall">
    {#if copied}
      <h3 role="status">Copied {copied} {copied === 1 ? 'filter' : 'filters'} to your account</h3>
      <p>Open Scenes or Moments and choose Saved filters in the filter panel.</p>
    {/if}
    <div class="buttons"><a class="do main" href="#/scenes">Scenes</a><a class="do" href="#/moments">Moments</a><button class="do" onclick={reset}>Import again</button></div>
  </div></div>
{:else if preview && busy}
  {@const scenes = library && !result}
  {@const total = scenes ? progress?.total : selected.length + copied}
  {@const value = scenes ? Math.round(count.current) : copied}
  {@const phase = scenes ? progress ? phases[progress.phase] : 'Reading Stash' : 'Copying filters'}
  <div class="sets"><div class="set1 tall">
    <h3 role="status">{phase}…</h3>
    {#if total}
      <p><b class="count">{num(value)}</b> of {num(total)} {scenes ? 'scenes' : 'filters'}</p>
      <progress aria-label={phase} max={total} {value}></progress>
    {:else}
      <progress aria-label={phase}></progress>
    {/if}
    {#if scenes && progress}{@render tally(progress.new, progress.existing, progress.skipped, true)}{/if}
    <p>Keep this tab open until the import finishes.</p>
  </div></div>
{:else if preview}
  <h3>In Stash</h3>
  <div class="counts">
    {#each [[preview.stats.scene_count, 'Scenes'], [preview.stats.performer_count, 'Performers'], [preview.stats.tag_count, 'Tags']] as [n, label]}
      <div><b>{num(+n)}</b>{label}</div>
    {/each}
  </div>
  {#if !result}
    <h3>Video folders</h3>
    {#if folders.length}
      <p class="copyHelp">Choose folders to import. Alcova checks existing folders for matching scenes and fills in missing details.</p>
      <div class="sets group">
        {#each folders as folder}
          <label class="tick"><input type="checkbox" checked={folder.enabled} onchange={e => selectFolder(folder, e.currentTarget.checked)} /><span class="word">{folder.source}</span></label>
          {#if folder.enabled}
            <div class="set1 tall">
              {#if browsing === folder.source}
                <strong>Choose a folder in Alcova</strong>
                <Folders choose={async path => { folder.path = path; browsing = '' }} cancel={() => browsing = ''} />
              {:else}
                <label>Folder in Alcova<input bind:value={folder.path} autocapitalize="off" spellcheck="false" /></label>
                <button class="do" onclick={() => browsing = folder.source}>Browse folders</button>
              {/if}
            </div>
          {/if}
        {/each}
        {#if mapped.length}
          <div class="set1 tall">
            <label>Library name for new folders<input maxlength="60" bind:value={name} /></label>
            <p>New folders go into a private library with external lookups off. Existing folders keep their sharing settings.</p>
          </div>
        {/if}
      </div>
    {:else}
      <p class="copyHelp">Stash didn’t return video folders. Check access to Stash settings or <a href="#/settings/libraries">add folders manually</a>.</p>
    {/if}
    <h3>Library data</h3>
    <p class="copyHelp">{mapped.length ? 'Choose what to bring over with your videos.' : 'Leave folders unchecked to update matching videos already in Alcova. Existing details stay as they are.'} You can undo metadata changes in Changes.</p>
    <div class="sets group">
      <label class="tick"><input type="checkbox" bind:checked={details} />Scene details and studio</label>
      <label class="tick"><input type="checkbox" bind:checked={performers} />Add performers by name</label>
      <label class="tick"><input type="checkbox" bind:checked={tags} />Add tags by name</label>
    </div>
  {/if}
  <h3>Saved filters</h3>
  <p class="copyHelp">{ready ? 'Choose filters to copy. Existing filters stay as they are.' : 'No new filters are available to copy.'}</p>
  {#if copied}<p role="status">{copied} copied so far.</p>{/if}
  {#each groups as [page, label]}
    {@const items = preview.filters.filter(f => f.page === page && f.query)}
    {#if items.length}
      <div class="sets group">
        <label class="tick"><input type="checkbox" checked={items.every(f => selected.includes(f))} indeterminate={items.some(f => selected.includes(f)) && !items.every(f => selected.includes(f))} onchange={e => choose(items, e.currentTarget.checked)} />{label} ({items.length})</label>
        {#each items as item (item)}
          <label class="tick"><input type="checkbox" checked={selected.includes(item)} onchange={e => choose([item], e.currentTarget.checked)} /><span class="word">{item.name}</span></label>
        {/each}
      </div>
    {/if}
  {/each}
  {#if skipped.length}
    <details open={!ready}><summary>Left out ({skipped.length})</summary>
      {#each skipped as item}<div class="set1"><span class="word">{item.name}</span><small>{item.reason}</small></div>{/each}
    </details>
  {/if}
  {#if !browsing}
  <div class="buttons importActions"><button class="do" onclick={reset}>Back</button>
    <button class="do main" disabled={incomplete || (!selected.length && (!library || !!result))} onclick={copy}>{mapped.length && !result ? 'Check and import' : library && !result ? 'Import selected' : selected.length ? 'Copy ' + selected.length + (selected.length === 1 ? ' filter' : ' filters') : 'Copy selected'}</button>
  </div>
  {/if}
{:else}
  <form class="sets" onsubmit={connect} autocomplete="off">
    <div class="set1 tall"><h3>One-time import</h3>
      <p>Create a library from Stash folders, update matching videos or copy saved filters. Alcova reads from Stash without changing it or copying video files.</p>
    </div>
    <div class="set1 tall">
      <label>Stash address<input type="text" inputmode="url" required bind:value={address} disabled={busy} placeholder="stash:9999" autocapitalize="off" spellcheck="false" /></label>
      <p>Enter a host or IP address. Alcova uses HTTP and port 9999 unless you specify them.</p>
      <label>API key <small>Optional</small><input type="password" bind:value={key} disabled={busy} autocomplete="off" maxlength="3999" /></label>
      <p>Find it in Stash under Settings → Security. Alcova uses it for this import and doesn’t save it.</p>
      {#if key && !address.trim().toLowerCase().startsWith('https:')}<p role="status">HTTP sends your key unencrypted. Only use it on a trusted local network.</p>{/if}
    </div>
    <div class="set1"><button class="do main" disabled={busy || !address.trim()}>{busy ? 'Connecting…' : 'Preview library'}</button></div>
  </form>
{/if}

<style>
  progress{width:100%;height:10px;accent-color:var(--accent)}
  .count{font-variant-numeric:tabular-nums;color:var(--ink)}
  h2{scroll-margin-top:90px}
  h2:focus{outline:none}
  @media(max-width:760px){
    .importActions{position:sticky;bottom:calc(80px + env(safe-area-inset-bottom));background:var(--bg);padding:8px 0;z-index:1}
    .importActions .main{flex:1}
    .tick,summary{scroll-margin-bottom:155px}
  }
  .steps,.counts{display:flex;gap:12px;margin:18px 0 24px;color:var(--dim);font-size:14px}
  .steps span{display:flex;gap:7px;align-items:center;font-weight:600}
  .steps b{display:grid;place-items:center;background:var(--up);width:26px;height:26px;border-radius:50%}
  .steps [aria-current],.past{color:var(--accent)}
  .steps [aria-current] b{background:var(--accent);color:var(--on)}
  .steps :global(svg){width:16px}
  label{font-weight:600}
  input:not([type=checkbox]){width:100%;margin-top:7px;padding:12px 14px;border:none;border-radius:12px;background:var(--up);font-size:16px;font-weight:400}
  small,.copyHelp{color:var(--dim);font-weight:400}
  .copyHelp{margin:5px 0 14px}
  .counts>div{flex:1;background:var(--bg2);border-radius:14px;padding:14px}
  .counts{margin-top:8px}
  .counts b{display:block;color:var(--ink);font-size:24px;overflow-wrap:anywhere}
  .counts.tally{width:100%;margin:4px 0}
  .tally>div{background:var(--up);min-width:0;padding:12px 8px;overflow-wrap:anywhere}
  .complete{display:flex;align-items:center;gap:10px}
  .complete :global(svg){flex:none;width:26px;height:26px;background:#15804a;color:white;border-radius:50%;padding:4px}
  .group{margin-bottom:10px;padding-block:6px}
  .tick{min-height:44px}
  .tick+.tick{border-top:1px solid var(--line)}
  .group:has(.word) .tick+.tick{padding-left:16px}
  a:not(.do){color:var(--accent);text-decoration:underline}
  .tick input{flex:none}
  .group .set1 label{display:block;width:100%}
  .group .set1{min-width:0}
  .word{overflow-wrap:anywhere}
  details{padding:10px 0}
  summary{cursor:pointer;color:var(--dim);padding:10px 0}
  .buttons{margin-top:16px}
  a.do{display:grid;place-items:center}
  @media(max-width:480px){.steps,.counts{gap:7px;font-size:13px}.counts>div{padding:10px}.steps span{gap:4px}}
</style>
