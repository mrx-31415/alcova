<script lang="ts">
  import { tick } from 'svelte'
  import { app } from './lib/state.svelte'
  import { api, type Schemas } from './lib/api'
  import { bytes, num } from './lib/format'
  import Folders from './Folders.svelte'
  import Icon from './Icon.svelte'

  type Folder = Schemas['FolderCheck']
  let s = $state.raw<Schemas['StashConnection']>(), preview = $state.raw<Schemas['StashPreview']>()
  let editing = $state(false), busy = $state(false), error = $state(''), heading: HTMLHeadingElement
  let address = $state(''), key = $state(''), database = $state(''), pictures = $state('')
  let folders = $state<Folder[]>([]), library = $state('Stash'), leave = $state<string[]>([]), browsing = $state(-1)
  const copy = $derived(s?.copy), running = $derived(copy?.state === 'running' || copy?.state === 'waiting')
  const connected = $derived(!!(s?.address || s?.database))
  const incomplete = $derived(!library.trim() || folders.some(f => f.copy && !f.here.trim()) || (folders.length > 0 && !folders.some(f => f.copy)))
  const PHASES: Record<string, string> = { 'backing up': 'Stash makes a backup', downloading: 'Downloading Stash’s backup', unpacking: 'Unpacking pictures', reading: 'Reading Stash', tags: 'Reading tags', studios: 'Reading studios', performers: 'Reading performers', scenes: 'Reading scenes', pictures: 'Reading pictures', checking: 'Comparing every value with Stash', saving: 'Adding the copy', finishing: 'Finishing' }
  const KINDS = [['scenes', 'Scenes'], ['performers', 'Performers'], ['studios', 'Studios'], ['tags', 'Tags'], ['moments', 'Moments']] as const
  const focus = async () => { await tick(); heading?.focus() }
  const leaveText = (plugin: string) => `managed by: ${plugin}`.toLowerCase()

  async function load() {
    try {
      s = await api.get<Schemas['StashConnection']>('/stash')
      if (!editing) { address = s.address ?? ''; database = s.database ?? ''; pictures = s.pictures ?? '' }
      library = s.library
    } catch (e) { error = (e as Error).message }
  }
  load()
  // The copy runs on the server: whoever comes back, or reloads, sees how it goes.
  let seen = app.work
  $effect(() => { if (app.work !== seen) { seen = app.work; if (running || copy?.state === 'waiting') load() } })
  $effect(() => { if (!running) return; const t = window.setInterval(load, 2000); return () => window.clearInterval(t) })

  async function save(e: SubmitEvent) {
    e.preventDefault()
    if (busy) return
    busy = true; error = ''
    try {
      s = await api.put<Schemas['StashConnection']>('/stash', { address: address.trim() || null, key: key || undefined, database: database.trim() || null, pictures: pictures.trim() || null })
      key = ''; editing = false; preview = undefined
      if (!s.copied) await look(); else await focus()
    } catch (e) { error = (e as Error).message; await focus() }
    finally { busy = false }
  }
  async function forgetKey() {
    busy = true; error = ''
    try { await api.delete('/stash/key'); await load() } catch (e) { error = (e as Error).message } finally { busy = false }
  }
  async function look() {
    busy = true; error = ''
    try {
      const first = !preview
      preview = await api.post<Schemas['StashPreview']>('/stash/preview', first ? {} : { folders: folders.map(({ stash, here, copy }) => ({ stash, here, copy })), leave })
      folders = preview.folders.map(f => ({ ...f }))
      if (first) leave = s?.leave.length ? [...s.leave] : preview.plugin_tags.map(p => leaveText(p.plugin))
      await focus()
    } catch (e) { error = (e as Error).message; await focus() }
    finally { busy = false }
  }
  async function start() {
    busy = true; error = ''
    try {
      s = await api.post<Schemas['StashConnection']>('/stash/copy', { folders: folders.map(({ stash, here, copy }) => ({ stash, here, copy })), library: library.trim(), leave })
      preview = undefined
      await focus()
    } catch (e) { error = (e as Error).message; await focus() }
    finally { busy = false }
  }
  function toggle(plugin: string, on: boolean) { const t = leaveText(plugin); leave = on ? [...leave.filter(x => x !== t), t] : leave.filter(x => x !== t) }
</script>

<h2 tabindex="-1" bind:this={heading}>Connect to Stash</h2>
<p class="copyHelp">Alcova makes a complete copy of a Stash library, so you can try Alcova and keep using Stash. Stash is only read: nothing in it changes, and no video is copied.</p>
{#if error}<p class="wrong" role="alert">{error}</p>{/if}

{#if running && copy}
  {@const share = copy.of ? Math.min(copy.done / copy.of, 1) : null}
  {@const size = copy.phase === 'downloading'}
  <div class="sets"><div class="set1 tall"><div class="lines" aria-live="polite"><div class="batch"><span>
    <b role="status">Copying from Stash{#if share != null}<small class="count">{Math.round(share * 100)}%</small>{/if}</b>
    <i class="meter" class:busy={share == null} role="progressbar" aria-label="Copying from Stash" aria-valuemin={0} aria-valuemax={100} aria-valuenow={share == null ? undefined : Math.round(share * 100)}><i style:width={share == null ? null : `${Math.max(share * 100, 1.5)}%`}></i></i>
    <span class="now flat"><span class="what"><b>{PHASES[copy.phase ?? ''] ?? 'Waiting to start'}</b>{#if copy.of}<small>{size ? bytes(copy.done) : num(copy.done)} of {size ? bytes(copy.of) : num(copy.of)}</small>{/if}</span></span>
  </span></div></div>
    <p class="copyHelp">You can leave this page. The copy goes on in the background, and coming back doesn’t start it again. <a href="#/settings/work">Background work</a></p>
  </div></div>
{:else if copy?.state === 'done' && s?.copied && copy.counts}
  {@const n = copy.counts}
  <div class="sets"><div class="set1 tall">
    <h3 role="status" class="complete"><Icon name="check" />Copied from Stash</h3>
    <div class="tally" role="table" aria-label="What came over">
      <div role="row" class="th"><span role="columnheader"></span><span role="columnheader">New</span><span role="columnheader">Here already</span><span role="columnheader">Left out</span></div>
      {#each KINDS as [k, label]}
        <div role="row"><span role="rowheader">{label}</span><b role="cell">{num(n[k].new)}</b><b role="cell">{num(n[k].existing)}</b><b role="cell">{num(n[k].skipped)}</b></div>
      {/each}
    </div>
    <p>{num(n.history)} plays and Os, and {num(n.filters)} saved {n.filters === 1 ? 'filter' : 'filters'}, are yours now.{n.scenes.existing ? ' Scenes that were here already only got what they lacked.' : ''}</p>
    {#if copy.left_out.length}
      <details><summary>Stayed in Stash ({copy.left_out.length})</summary><ul class="left">{#each copy.left_out as l}<li>{l}</li>{/each}</ul></details>
    {/if}
    <p>Alcova makes previews in the background. <a href="#/settings/work">Background work</a></p>
    <div class="buttons"><a class="do main" href="#/scenes">Scenes</a><a class="do" href="#/changes/{s.copied}">Review or undo</a></div>
  </div></div>
{:else if copy?.state === 'failed'}
  <div class="sets"><div class="set1 tall">
    <h3 role="status">The copy didn’t finish</h3>
    <p class="wrong">{copy.error}</p>
    <p>Nothing was kept. Check the connection below and try again.</p>
  </div></div>
{/if}

{#if !running}
  {#if s && (!connected || editing)}
    <form class="sets" onsubmit={save} autocomplete="off">
      <div class="set1 tall">
        <label>Stash address<input type="text" inputmode="url" bind:value={address} disabled={busy} placeholder="stash:9999" autocapitalize="off" spellcheck="false" /></label>
        <p>A host or IP address. Alcova uses HTTP and port 9999 unless you say otherwise.</p>
        <label>API key <small>{s.has_key ? 'Kept. Type a new one to replace it' : 'If Stash asks for one'}</small><input type="password" bind:value={key} disabled={busy} autocomplete="off" maxlength="3999" /></label>
        <p>In Stash under Settings → Security. Alcova keeps it on the server, apart from the library, and never shows it again.</p>
        {#if (key || s.has_key) && address.trim() && !address.trim().toLowerCase().startsWith('https:')}<p role="status">HTTP sends your key unencrypted. Only use it on a trusted local network.</p>{/if}
      </div>
      <details class="set1 tall" open={!!s.database}>
        <summary>Read Stash’s files directly</summary>
        <p>Not needed: Stash makes a backup and Alcova downloads it, with a progress bar. If Alcova can read Stash’s files, such as on the same computer, it can read them directly instead.</p>
        <label>Stash’s database file<input type="text" bind:value={database} disabled={busy} placeholder="/root/.stash/stash-go.sqlite" autocapitalize="off" spellcheck="false" /></label>
        <label>Stash’s blobs folder <small>If pictures are kept as files</small><input type="text" bind:value={pictures} disabled={busy} placeholder="Beside the database" autocapitalize="off" spellcheck="false" /></label>
      </details>
      <div class="set1 buttons">
        <button class="do main" disabled={busy || !(address.trim() || database.trim())}>{busy ? 'Connecting…' : 'Connect'}</button>
        {#if connected}<button type="button" class="do" disabled={busy} onclick={() => { editing = false; load() }}>Cancel</button>{/if}
      </div>
    </form>
  {:else if s && connected}
    <div class="sets"><div class="set1 tall">
      <h3>Connection</h3>
      {#if s.address}<p class="path">Address: {s.address}</p>{/if}
      {#if s.database}<p class="path">Database file: {s.database}</p>{/if}
      <p>{s.route === 'file' ? 'Alcova reads Stash’s database file.' : 'Stash makes a backup of its database, and Alcova downloads it. An older Stash that can’t is read through its web API.'} API key: {s.has_key ? 'kept on the server' : 'none'}.</p>
      <div class="buttons">
        <button class="do" disabled={busy} onclick={() => { editing = true; preview = undefined }}>Change</button>
        {#if s.has_key}<button class="do" disabled={busy} onclick={forgetKey}>Remove key</button>{/if}
        {#if !preview && !s.copied}<button class="do main" disabled={busy} onclick={look}>{busy ? 'Looking…' : 'Preview the copy'}</button>{/if}
      </div>
      {#if s.copied && copy?.state !== 'done'}<p>Stash is copied. To copy it again, undo that copy under <a href="#/changes/{s.copied}">Changes</a>.</p>{/if}
    </div></div>
  {/if}

  {#if preview && !editing && !s?.copied}
    <h3>In Stash</h3>
    <div class="counts">
      {#each preview.counts as c}<div><b>{num(c.count)}</b>{c.what}</div>{/each}
    </div>
    <h3>Video folders</h3>
    <p class="copyHelp">Where each of Stash’s folders is on this computer. Folders already in a library here keep their scenes: those are matched and only get what they lack. Others go into a new library.</p>
    <div class="sets group">
      {#each folders as f, i}
        <label class="tick"><input type="checkbox" bind:checked={f.copy} /><span class="word">{f.stash}</span></label>
        {#if f.copy}
          <div class="set1 tall">
            {#if browsing === i}
              <strong>Choose the folder here</strong>
              <Folders choose={async path => { f.here = path; browsing = -1; await look() }} cancel={() => browsing = -1} />
            {:else}
              <label>Here<input bind:value={f.here} onchange={look} autocapitalize="off" spellcheck="false" /></label>
              <p class:wrong={f.tried > 0 && f.found * 10 < f.tried * 9}>{f.tried ? `${num(f.found)} of ${num(f.tried)} files tried are there.` : 'Nothing to try in it.'}</p>
              <button class="do" onclick={() => browsing = i}>Browse folders</button>
            {/if}
          </div>
        {/if}
      {/each}
      <div class="set1 tall"><label>Library for new folders<input maxlength="60" bind:value={library} /></label></div>
    </div>
    {#if preview.plugin_tags.length}
      <h3>Tags made by plugins</h3>
      <div class="sets group">
        {#each preview.plugin_tags as p}
          <label class="tick"><input type="checkbox" checked={leave.includes(leaveText(p.plugin))} onchange={e => toggle(p.plugin, e.currentTarget.checked)} /><span class="word">Leave out {num(p.tags)} {p.tags === 1 ? 'tag' : 'tags'} made by {p.plugin}</span></label>
        {/each}
      </div>
    {/if}
    {#if preview.warnings.length}{#each preview.warnings as w}<p class="wrong">{w}</p>{/each}{/if}
    <h3>Stays in Stash</h3>
    {#if preview.left_out.length}
      <ul class="left">{#each preview.left_out as l}<li>{l}</li>{/each}</ul>
    {:else}
      <p class="copyHelp">Everything else comes over: moments, plays and where you stopped, ratings, Os, StashDB links, performer details and photos, the tag tree and saved filters.</p>
    {/if}
    {#if browsing < 0}
      <div class="buttons importActions"><button class="do" disabled={busy} onclick={() => preview = undefined}>Back</button>
        <button class="do main" disabled={busy || incomplete} onclick={start}>Copy everything</button>
      </div>
    {/if}
  {/if}
{/if}

<style>
  h2{scroll-margin-top:90px}
  h2:focus{outline:none}
  @media(max-width:760px){
    .importActions{position:sticky;bottom:calc(80px + env(safe-area-inset-bottom));background:var(--bg);padding:8px 0;z-index:1}
    .importActions .main{flex:1}
  }
  label{font-weight:600}
  input:not([type=checkbox]){width:100%;margin-top:7px;padding:12px 14px;border:none;border-radius:12px;background:var(--up);font-size:16px;font-weight:400}
  small,.copyHelp{color:var(--dim);font-weight:400}
  .copyHelp{margin:5px 0 14px}
  .counts{display:flex;gap:12px;margin:8px 0 24px;color:var(--dim);font-size:14px}
  .counts>div{flex:1;background:var(--bg2);border-radius:14px;padding:14px;min-width:0}
  .counts b{display:block;color:var(--ink);font-size:24px;overflow-wrap:anywhere}
  .tally{display:grid;gap:4px;width:100%;font-size:14px}
  .tally>div{display:grid;grid-template-columns:minmax(0,1.4fr) repeat(3,minmax(0,1fr));gap:6px;align-items:center}
  .tally b{background:var(--up);border-radius:10px;padding:8px;font-variant-numeric:tabular-nums;overflow-wrap:anywhere}
  .tally .th{color:var(--dim)}
  .complete{display:flex;align-items:center;gap:10px}
  .complete :global(svg){flex:none;width:26px;height:26px;background:#15804a;color:white;border-radius:50%;padding:4px}
  .group{margin-bottom:10px;padding-block:6px}
  .tick{min-height:44px}
  .tick+.tick{border-top:1px solid var(--line)}
  a:not(.do){color:var(--accent);text-decoration:underline}
  .tick input{flex:none}
  .group .set1 label{display:block;width:100%}
  .group .set1{min-width:0}
  .word,.left li{overflow-wrap:anywhere}
  .left{margin:4px 0 14px;padding-left:20px;color:var(--dim)}
  details{padding:10px 0}
  .buttons{margin-top:16px}
  a.do{display:grid;place-items:center}
  @media(max-width:480px){.counts{gap:7px;font-size:13px;flex-wrap:wrap}.counts>div{padding:10px;flex-basis:40%}}
</style>
