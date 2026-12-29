<script lang="ts">
  import { tick } from 'svelte'
  import { app } from './lib/state.svelte'
  import { api, type Schemas } from './lib/api'
  import { ago, bytes, num, took } from './lib/format'
  import { demo } from './lib/demo.svelte'
  import { startHelp } from './lib/tour.svelte'
  import Folders from './Folders.svelte'
  import Icon from './Icon.svelte'
  import StashPictures from './StashPictures.svelte'
  import { PHASES, reach } from './lib/stash'

  type Folder = Schemas['FolderCheck']
  let real = $state.raw<Schemas['StashConnection']>(), preview = $state.raw<Schemas['StashPreview']>()
  // Help shows an example of a connection, up to where it has ended.
  const s = $derived(demo.leave?.s ?? real)
  let editing = $state(false), busy = $state(false), error = $state(''), heading: HTMLHeadingElement
  let address = $state(''), key = $state(''), database = $state(''), pictures = $state('')
  let folders = $state<Folder[]>([]), library = $state('Stash'), leave = $state<string[]>([]), browsing = $state(-1)
  const copy = $derived(s?.copy), running = $derived(copy?.state === 'running' || copy?.state === 'waiting')
  const left = $derived(s?.left), moving = $derived(!!s?.leaving && s.leaving.state !== 'failed')
  const connected = $derived(!!(s?.address || s?.database) && !left)
  const incomplete = $derived(!library.trim() || folders.some(f => f.copy && !f.here.trim()) || (folders.length > 0 && !folders.some(f => f.copy)))
  const KINDS = [['scenes', 'Scenes'], ['performers', 'Performers'], ['studios', 'Studios'], ['tags', 'Tags'], ['moments', 'Moments']] as const
  const sync = $derived(s?.sync), syncing = $derived(!!sync?.now)
  let choices = $state.raw<Schemas['StashChoice'][]>([]), gone = $state.raw<Schemas['StashGone'][]>([])
  const EVERY = [[15, 'Every 15 minutes'], [60, 'Every hour'], [360, 'Every 6 hours'], [1440, 'Once a day']] as const
  const WHAT: Record<string, string> = { scene: 'Scene', performer: 'Performer', studio: 'Studio', tag: 'Tag', moment: 'Moment' }
  const FIELD: Record<string, string> = { studio_id: 'studio', parent_id: 'parent studio', tag_id: 'tag', end_seconds: 'end', production_date: 'production date', parents: 'parent tags', services: 'database ids' }
  const focus = async () => { await tick(); heading?.focus() }
  const leaveText = (plugin: string) => `managed by: ${plugin}`.toLowerCase()

  async function load() {
    try {
      real = await api.get<Schemas['StashConnection']>('/stash')
      if (!editing) { address = real.address ?? ''; database = real.database ?? ''; pictures = real.pictures ?? '' }
      library = real.library
      choices = real.sync?.choices ? await api.get<Schemas['StashChoice'][]>('/stash/choices') : []
      gone = real.sync?.gone ? await api.get<Schemas['StashGone'][]>('/stash/gone') : []
    } catch (e) { error = (e as Error).message }
  }
  load()
  // The copy runs on the server: whoever comes back, or reloads, sees how it goes.
  let seen = app.work
  $effect(() => { if (app.work !== seen) { seen = app.work; if (running || copy?.state === 'waiting' || s?.sync || moving) load() } })
  $effect(() => { if (!running && !syncing && !moving) return; const t = window.setInterval(load, 2000); return () => window.clearInterval(t) })

  async function save(e: SubmitEvent) {
    e.preventDefault()
    if (busy) return
    busy = true; error = ''
    try {
      real = await api.put<Schemas['StashConnection']>('/stash', { address: address.trim() || null, key: key || undefined, database: database.trim() || null, pictures: pictures.trim() || null })
      key = ''; editing = false; preview = undefined
      if (!real.copied) await look(); else await focus()
    } catch (e) { error = (e as Error).message; await focus() }
    finally { busy = false }
  }
  async function forgetKey() {
    busy = true; error = ''
    try { await api.delete('/stash/key'); await load() } catch (e) { error = (e as Error).message } finally { busy = false }
  }
  async function cancel() {
    busy = true; error = ''
    try { await api.delete('/stash/copy'); await load(); await focus() } catch (e) { error = (e as Error).message } finally { busy = false }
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
      real = await api.post<Schemas['StashConnection']>('/stash/copy', { folders: folders.map(({ stash, here, copy }) => ({ stash, here, copy })), library: library.trim(), leave, pictures: blobs, generated: made, own_pictures: keep })
      preview = undefined
      await focus()
    } catch (e) { error = (e as Error).message; await focus() }
    finally { busy = false }
  }
  async function every(on: boolean, minutes: number) {
    try { await api.put('/stash/sync', { on, every_minutes: minutes }); await load() } catch (e) { error = (e as Error).message }
  }
  // Sending back starts with a dry run: what would go, read from Stash, before anything is sent.
  let dry = $state.raw<Schemas['DryRun']>(), checking = $state(false)
  const THEN: Record<string, string> = { send: 'Goes to Stash', already: 'Stash has it already', changed: 'Changed in Stash too: you choose', gone: 'Gone from Stash: not sent', reused: 'Stash’s id names something else now: not sent', missing: 'Not sent' }
  async function lookFirst() {
    checking = true; error = ''
    try { dry = await api.get<Schemas['DryRun']>('/stash/send') } catch (e) { error = (e as Error).message } finally { checking = false }
  }
  async function sending(on: boolean) {
    busy = true
    try { await api.put('/stash/send', { on }); dry = undefined; await load() } catch (e) { error = (e as Error).message } finally { busy = false }
  }
  const sentWords = (l: Schemas['LastSend']) => {
    const parts = [l.sent && `${num(l.sent)} ${l.sent === 1 ? 'change' : 'changes'}`, l.plays && `${num(l.plays)} ${l.plays === 1 ? 'play' : 'plays'}`].filter(Boolean)
    return parts.length ? `Sent ${parts.join(' and ')} ${ago(l.at)}.` : `Nothing to send ${ago(l.at)}.`
  }
  async function syncNow() {
    busy = true
    try { await api.post('/stash/sync', undefined); await load() } catch (e) { error = (e as Error).message } finally { busy = false }
  }
  async function choose(c: Schemas['StashChoice'], keep: 'stash' | 'alcova') {
    try { await api.post('/stash/choices', { kind: c.kind, item: c.item, field: c.field, keep }); await load() } catch (e) { error = (e as Error).message }
  }
  // Whether both hold the same, as far as Alcova knows: what Stash changed since the last sync it learns at the next.
  // Right after a copy both hold the same, so that counts like a sync until the first one.
  const agreedAt = $derived(sync?.last?.at ?? (copy?.state === 'done' ? copy.at : undefined))
  const behind = (y: Schemas['SyncState']) => {
    const n = (k: number, one: string, many: string) => `${num(k)} ${k === 1 ? one : many}`
    return [
      agreedAt == null ? 'not synced yet' : y.last && !y.last.ok && 'Stash couldn’t be reached at the last sync',
      y.choices && `${n(y.choices, 'change', 'changes')} to choose below`,
      y.waiting && (y.send.on ? n(y.waiting, 'change here goes', 'changes here go') + ' with the next sync' : n(y.waiting, 'change here isn’t', 'changes here aren’t') + ' in Stash'),
      y.send.on && y.last_send?.error && 'the last send stopped',
      y.send.on && y.not_sent.length && `${n(y.not_sent.length, 'change', 'changes')} not sent`,
    ].filter(Boolean) as string[]
  }
  const said = (l: Schemas['LastSync']) => {
    const n = l.synced, b = l.brought
    if (!n || !b) return 'Nothing changed in Stash.'
    const fresh = b.scenes.new + b.performers.new + b.studios.new + b.tags.new + b.moments.new
    const parts = [n.updated && `${num(n.updated)} ${n.updated === 1 ? 'value' : 'values'} changed`, fresh && `${num(fresh)} new`, n.gone && `${num(n.gone)} gone`, n.back && `${num(n.back)} back`,
      n.plays && `${num(n.plays)} ${n.plays === 1 ? 'play' : 'plays'}`, n.choices && `${num(n.choices)} to choose`].filter(Boolean)
    return parts.length ? parts.join(', ') + '.' : 'Stash and Alcova agree again.'
  }
  // Moving for good: first what still differs, and what Alcova only shows from Stash's folder.
  let asked = $state.raw<Schemas['BeforeLeaving']>(), files = $state(true), clips = $state<'make' | 'copy'>('make')
  const before = $derived(demo.leave ? demo.leave.before : asked)
  // Clips of moments can be made anew instead: then only the rest is copied, and they still need room.
  const own = $derived(clips === 'make' && before?.new_clip_bytes != null)
  const copies = $derived(before ? { files: before.files - (own ? before.clips : 0), bytes: before.bytes - (own ? before.clip_bytes : 0) } : { files: 0, bytes: 0 })
  const needs = (b: Schemas['BeforeLeaving'], make: boolean) => b.bytes + (make ? (b.new_clip_bytes ?? 0) - b.clip_bytes : 0) + 5e8
  const fits = $derived(!before || needs(before, own) < before.room)
  const stays = (y: Schemas['SyncState']) => {
    const n = (k: number, one: string, many: string) => `${num(k)} ${k === 1 ? one : many}`
    return [
      y.choices && `${n(y.choices, 'change waits', 'changes wait')} for your choice. What you don’t choose stays as Alcova has it.`,
      y.waiting && `${n(y.waiting, 'change here isn’t', 'changes here aren’t')} in Stash, and won’t go there.`,
      y.send.on && y.not_sent.length && `${n(y.not_sent.length, 'change', 'changes')} couldn’t be sent to Stash.`,
    ].filter(Boolean) as string[]
  }
  async function lookBefore() {
    busy = true; error = ''
    try { asked = await api.get<Schemas['BeforeLeaving']>('/stash/leave'); files = true; clips = asked.new_clip_bytes == null ? 'copy' : 'make'; await load() } catch (e) { error = (e as Error).message } finally { busy = false }
  }
  async function leaveStash() {
    busy = true; error = ''
    try { real = await api.post<Schemas['StashConnection']>('/stash/leave', { files: files && fits && !!before?.files, clips: files && fits && own ? 'make' : 'copy' }); asked = undefined; await focus() } catch (e) { error = (e as Error).message } finally { busy = false }
  }
  async function stay() {
    busy = true; error = ''
    try { await api.delete('/stash/leave'); await load(); await focus() } catch (e) { error = (e as Error).message } finally { busy = false }
  }
  // Where Stash's covers and photos are, for the copy.
  let blobs = $state<string | null>(null), made = $state<string | null>(null), keep = $state(false), seeking = $state(false)
  // What gives no progress says for how long it has been going.
  let now = $state(Date.now())
  $effect(() => { if (!running && !syncing) return; const t = setInterval(() => (now = Date.now()), 1000); return () => clearInterval(t) })
  const link = (k: string, i: number) => (k === 'scene' || k === 'performer' || k === 'studio' ? `#/${k}/${i}` : null)
  function toggle(plugin: string, on: boolean) { const t = leaveText(plugin); leave = on ? [...leave.filter(x => x !== t), t] : leave.filter(x => x !== t) }
</script>

<h2 tabindex="-1" bind:this={heading}>Connect to Stash</h2><p class="scope">For everyone on this server</p>
<p class="copyHelp">Alcova makes a complete copy of a Stash library, so you can try Alcova and keep using Stash. Stash is only read: nothing in it changes, and no video is copied.</p>
{#if error}<p class="wrong" role="alert">{error}</p>{/if}

{#if left}
  <div class="sets"><div class="set1 tall">
    <h3 role="status" class="complete"><Icon name="check" />Alcova is the only home now</h3>
    <p>You moved for good on {new Date(left.at * 1000).toLocaleDateString([], { dateStyle: 'long' })}. {s?.copied ? 'Nothing comes from Stash or goes there any more, and Alcova forgot its key.' : 'It needs nothing from Stash any more.'}</p>
    {#if left.files}<p>{num(left.files)} {left.files === 1 ? 'file' : 'files'} with previews and pictures came along.{left.skipped ? ` ${num(left.skipped)} couldn’t be read, so Alcova makes its own when you ask for missing pictures.` : ''} <a href="#/settings/work">Background work</a></p>{/if}
    {#if left.clips}<p>Alcova makes its own clips for {num(left.clips)} {left.clips === 1 ? 'moment' : 'moments'} in the background. <a href="#/settings/work">Background work</a></p>{/if}
    {#if s?.copied}<p class="copyHelp">Alcova still knows what everything is called in Stash, so you can connect the same Stash again.</p>{/if}
    {#if !editing}<div class="buttons"><button class="do" onclick={() => (editing = true)}>{s?.copied ? 'Connect again' : 'Connect to a Stash'}</button></div>{/if}
  </div></div>
{:else if moving && s?.leaving}
  {@const l = s.leaving}
  {@const share = l.of ? Math.min(l.done / l.of, 1) : null}
  <div class="sets"><div class="set1 tall"><div class="lines" aria-live="polite"><div class="batch"><span>
    <b role="status">Moving for good{#if share != null}<small class="count">{Math.round(share * 100)}%</small>{/if}</b>
    <i class="meter" class:busy={share == null} role="progressbar" aria-label="Moving for good" aria-valuemin={0} aria-valuemax={100} aria-valuenow={share == null ? undefined : Math.round(share * 100)}><i style:width={share == null ? null : `${Math.max(share * 100, 1.5)}%`}></i></i>
    <span class="now flat"><span class="what"><b>{l.state === 'waiting' ? 'Waiting to start' : 'Copying previews and pictures'}</b>{#if l.of}<small>{bytes(l.done)} of {bytes(l.of)}</small>{/if}</span></span>
  </span></div></div>
    <p class="copyHelp">You can leave this page. The connection ends when everything is here.</p>
    <div class="buttons"><button class="do" disabled={busy} onclick={stay}>Stop</button></div>
  </div></div>
{:else if running && copy}
  {@const share = copy.of ? Math.min(copy.done / copy.of, 1) : null}
  <div class="sets"><div class="set1 tall"><div class="lines" aria-live="polite"><div class="batch"><span>
    <b role="status">Copying from Stash{#if share != null}<small class="count">{Math.round(share * 100)}%</small>{/if}</b>
    <i class="meter" class:busy={share == null} role="progressbar" aria-label="Copying from Stash" aria-valuemin={0} aria-valuemax={100} aria-valuenow={share == null ? undefined : Math.round(share * 100)}><i style:width={share == null ? null : `${Math.max(share * 100, 1.5)}%`}></i></i>
    <span class="now flat"><span class="what"><b>{PHASES[copy.phase ?? ''] ?? 'Waiting to start'}</b>{#if copy.phase}<small>{reach(copy, now)}</small>{/if}</span></span>
  </span></div></div>
    <p class="copyHelp">You can leave this page. The copy goes on in the background, and coming back doesn’t start it again. <a href="#/settings/work">Background work</a></p>
    {#if copy.phase !== 'saving' && copy.phase !== 'finishing'}<div class="buttons"><button class="do" disabled={busy} onclick={cancel}>Cancel the copy</button></div>{/if}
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

{#if sync && !running && !moving}
  <div class="sets"><div class="set1 tall">
    {#if !sync.now}
      {@const why = behind(sync)}
      <p class="insync" class:out={why.length}><b>{why.length ? 'Not in sync' : 'In sync'}</b>{why.length ? `: ${why.join(', ')}.` : agreedAt != null ? ` as of the ${sync.last ? 'sync' : 'copy'} ${ago(agreedAt)}.` : ''}</p>
    {/if}
    <div class="row" id="s-sync"><div><h3>Keep in sync</h3><p class="copyHelp">Alcova checks Stash for changes and brings them here.</p></div>
      <button class="flip" role="switch" aria-checked={sync.on} aria-label="Keep in sync" onclick={() => every(!sync.on, sync.every_minutes)}><i></i></button></div>
    {#if sync.on}
      <label class="how">How often
        <select value={sync.every_minutes} onchange={e => every(true, +(e.currentTarget as HTMLSelectElement).value)}>
          {#each EVERY as [m, label]}<option value={m}>{label}</option>{/each}
          {#if !EVERY.some(([m]) => m === sync.every_minutes)}<option value={sync.every_minutes}>Every {sync.every_minutes} minutes</option>{/if}
        </select></label>
    {/if}
    {#if sync.now}
      {@const n = sync.now}
      {@const share = n.of ? Math.min(n.done / n.of, 1) : null}
      <div class="lines" aria-live="polite"><div class="batch"><span>
        <b role="status">Syncing with Stash{#if share != null}<small class="count">{Math.round(share * 100)}%</small>{/if}</b>
        <i class="meter" class:busy={share == null} role="progressbar" aria-label="Syncing with Stash" aria-valuemin={0} aria-valuemax={100} aria-valuenow={share == null ? undefined : Math.round(share * 100)}><i style:width={share == null ? null : `${Math.max(share * 100, 1.5)}%`}></i></i>
        <span class="now flat"><span class="what"><b>{PHASES[n.phase ?? ''] ?? 'Waiting to start'}</b><small>{reach(n, now)}</small></span></span>
      </span></div></div>
    {:else if sync.last}
      {@const l = sync.last}
      {#if l.ok}
        <p role="status">Synced {ago(l.at)} in {took(l.seconds * 1000)}. {said(l)}{#if l.run} <a href="#/changes/{l.run}">Review or undo</a>{/if}</p>
      {:else}
        <p class="wrong" role="status">Stash couldn’t be reached {ago(l.at)}: {l.error}. Nothing changed here, and the next sync carries on.</p>
      {/if}
    {/if}
    {#if sync.on && sync.next_at && !sync.now}<p class="copyHelp">Next sync {sync.next_at <= Date.now() / 1000 + 30 ? 'soon' : `at ${new Date(sync.next_at * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}`}.</p>{/if}
    <div class="buttons"><button class="do main" disabled={busy || syncing} onclick={syncNow}>{syncing ? 'Syncing…' : 'Sync now'}</button></div>
    <div class="row send" id="s-two-way"><div><h3>Two-way sync</h3><p class="copyHelp">{sync.send.on ? 'What you change here goes to Stash after each sync, through Stash’s API. When both changed the same thing, you choose.' : 'What you change here stays in Alcova. Turn on to send it to Stash too.'}</p></div>
      <button class="flip" role="switch" aria-checked={sync.send.on || !!dry} aria-label="Two-way sync" disabled={busy || checking || !s?.address} onclick={() => (sync.send.on ? sending(false) : dry ? (dry = undefined) : lookFirst())}><i></i></button></div>
    {#if !s?.address}<p class="copyHelp">Sending needs Stash’s address and API key.</p>{/if}
    {#if checking}<p role="status">Checking with Stash what would go…</p>{/if}
    {#if dry && !sync.send.on}
      <div class="dry" aria-label="What would go to Stash">
        {#if dry.changes.length}
          <ul class="left">{#each dry.changes as d (`${d.kind}${d.item}${d.field}${d.alcova}`)}
            <li><b>{d.name || 'Untitled'}</b> · {d.field === 'play' ? 'a play' : d.field === 'o' ? 'an O' : FIELD[d.field] ?? d.field}{#if d.field !== 'play' && d.field !== 'o'}: {d.stash || 'nothing'} → {d.alcova || 'nothing'}{:else}, {d.alcova}{/if}
              <br><small>{THEN[d.then] ?? d.then}{#if d.note}: {d.note}{/if}</small></li>
          {/each}</ul>
          {#if dry.total > dry.changes.length}<p class="copyHelp">And {num(dry.total - dry.changes.length)} more.</p>{/if}
        {:else}<p>Nothing changed here yet. From now on, what you change goes to Stash.</p>{/if}
        <div class="buttons"><button class="do main" disabled={busy} onclick={() => sending(true)}>{dry.changes.some(d => d.then === 'send') ? 'Send these, and keep sending' : 'Turn on'}</button><button class="do" disabled={busy} onclick={() => (dry = undefined)}>Cancel</button></div>
      </div>
    {/if}
    {#if sync.send.on && sync.last_send}
      {@const l = sync.last_send}
      <p role="status">{sentWords(l)}{#if l.run} <a href="#/changes/{l.run}">Review or undo</a>{/if}</p>
      {#if l.error}<p class="wrong">{l.error}. What wasn’t sent goes with the next sync.</p>{/if}
    {/if}
    {#if sync.not_sent.length}
      <details><summary>Not sent ({sync.not_sent.length})</summary>
        <ul class="left">{#each sync.not_sent as n (`${n.kind}${n.item}${n.field}${n.at}`)}<li>{WHAT[n.kind] ?? n.kind} {n.name || 'Untitled'} · {FIELD[n.field] ?? n.field}: {n.note ?? (n.state === 'unsure' ? 'Stash didn’t answer; checked again next time' : 'waits for the next sync')}</li>{/each}</ul>
      </details>
    {/if}
  </div></div>
  {#if choices.length}
    <h3 class="sub">Needs your choice</h3>
    <p class="copyHelp">These changed both here and in Stash. Neither was overwritten.</p>
    <div class="sets choices">
      {#each choices as c (`${c.kind}${c.item}${c.field}`)}
        {@const to = link(c.kind, c.item)}
        <div class="set1 tall">
          <p><small>{WHAT[c.kind] ?? c.kind} · {FIELD[c.field] ?? c.field}</small><br>{#if to}<a href={to}>{c.name || 'Untitled'}</a>{:else}{c.name || 'Untitled'}{/if}</p>
          <div class="both"><div><small>Alcova</small><b class="word">{c.ours || 'Nothing'}</b></div><div><small>Stash</small><b class="word">{c.theirs || 'Nothing'}</b></div></div>
          <div class="buttons"><button class="do" onclick={() => choose(c, 'alcova')}>Keep Alcova’s</button><button class="do" onclick={() => choose(c, 'stash')}>Use Stash’s</button></div>
        </div>
      {/each}
    </div>
  {/if}
  {#if gone.length}
    <details><summary>Gone from Stash ({gone.length})</summary>
      <p class="copyHelp">These were deleted in Stash. They stay here until you delete them.</p>
      <ul class="left">{#each gone as g}{@const to = link(g.kind, g.item)}<li>{WHAT[g.kind] ?? g.kind}: {#if to}<a href={to}>{g.name || 'Untitled'}</a>{:else}{g.name || 'Untitled'}{/if}</li>{/each}</ul>
    </details>
  {/if}
{/if}

{#if s && !left && !running && !moving && (sync || (s.uses_folder && !s.copied))}
  <div class="sets"><div class="set1 tall" id="s-leave">
    <div class="h6"><h3>Move for good</h3><button class="help6" aria-label="Help with moving for good" title="Help with moving for good" onclick={() => startHelp('leave')}>?</button></div>
    <p class="copyHelp">{sync ? 'For when you are done with Stash. Alcova stops syncing, forgets the key and becomes the only home of your library. Nothing that came over changes, and neither does Stash.' : 'For when you are done with Stash. Alcova still shows previews and pictures from Stash’s folder, and copies them here first, so it no longer needs that folder.'}</p>
    {#if s.leaving}<p class="wrong" role="status">It stopped {ago(s.leaving.at)}: {s.leaving.error}. {sync ? 'You are still connected.' : 'What was copied stays.'}</p>{/if}
    {#if before}
      {@const differs = sync ? stays(sync) : []}
      <div class="dry" role="group" aria-label="Before you move">
        {#if differs.length}<ul class="left">{#each differs as d}<li>{d}</li>{/each}</ul>{/if}
        {#if sync}<p>{sync.last && !sync.last.ok ? 'The last sync didn’t reach Stash. ' : ''}What changed in Stash since {agreedAt == null ? 'the copy' : `the ${sync.last ? 'sync' : 'copy'} ${ago(agreedAt)}`} doesn’t come along. Sync once more if you used it since.</p>{:else if !before.files}<p>Alcova shows nothing from Stash’s folder any more.</p>{/if}
        {#if before.pictures}<p>{num(before.pictures)} {before.pictures === 1 ? 'cover or photo' : 'covers and photos'} {before.picture_bytes ? `(${bytes(before.picture_bytes)}) ` : ''}are copied to Alcova first.</p>{/if}
        {#if before.files}
          <label class="tick"><input type="checkbox" checked={files && fits} disabled={!fits} onchange={e => (files = e.currentTarget.checked)} /><span class="word">{#if copies.files || !own}Copy {num(copies.files)} {copies.files === 1 ? 'file' : 'files'} with previews and pictures ({bytes(copies.bytes)}){:else}Make new clips of moments{/if}</span></label>
          <p class="copyHelp">Stash made these, and Alcova shows them from Stash’s folder. Without a copy, Alcova makes its own when that folder is no longer there.</p>
          {#if before.clips && before.new_clip_bytes != null}
            <div class="clips1"><b>{num(before.clips)} {before.clips === 1 ? 'clip' : 'clips'} of moments</b>
              <div class="seg" role="group" aria-label="Clips of moments">{#each [['make', 'Make new ones'], ['copy', 'Copy Stash’s']] as const as [v, t] (v)}<button aria-pressed={clips === v} disabled={!files && fits} onclick={() => (clips = v)}>{t}</button>{/each}</div>
              <p class="copyHelp">{clips === 'make' ? `As if Stash was never there: with the length set under Background work, about ${bytes(before.new_clip_bytes)}. They are made in the background after the move, which can take days for a large library. Until a new one is ready, Stash’s plays if its folder is still there.` : `Kept as they are, ${bytes(before.clip_bytes)}. You can still make them again later, under Background work.`}</p></div>
          {/if}
          {#if !fits}<p class="wrong">There isn’t enough room: this needs {bytes(needs(before, own))}, and the disk with Alcova’s previews has {bytes(before.room)} left.</p>{/if}
        {/if}
        <div class="buttons"><button class="do main" disabled={busy || syncing || (!sync && before.files > 0 && !(files && fits))} onclick={leaveStash}>Move for good</button>{#if sync}<button class="do" disabled={busy || syncing} onclick={syncNow}>{syncing ? 'Syncing…' : 'Sync once more'}</button>{/if}<button class="do" disabled={busy} onclick={() => (asked = undefined)}>Cancel</button></div>
      </div>
    {:else}<div class="buttons"><button class="do" disabled={busy || syncing} onclick={lookBefore}>{busy ? 'Looking…' : 'See what it does'}</button></div>{/if}
  </div></div>
{/if}

{#if !running && !moving}
  {#if s && (editing || !(connected || left))}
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
        {#if connected || left}<button type="button" class="do" disabled={busy} onclick={() => { editing = false; load() }}>Cancel</button>{/if}
      </div>
    </form>
  {:else if s && connected}
    <div class="sets"><div class="set1 tall">
      <h3>Connection</h3>
      {#if s.address}<p class="path">Address: {s.address}</p>{/if}
      {#if s.database}<p class="path">Database file: {s.database}</p>{/if}
      {#if s.own}<p class="path">Covers and photos: {s.own.own ? 'copies in Alcova' : s.own.folder ? `shown from ${s.own.folder}${s.own.there ? '' : ', which can’t be read now. Is its disk on?'}` : 'copies in Alcova, got from Stash'}.{#if s.own.of} {num(s.own.done)} of {num(s.own.of)} are here.{:else if s.own.waiting} {num(s.own.waiting)} still to come.{/if}</p>{/if}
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
    <h3>Covers and photos</h3>
    <StashPictures bind:folder={blobs} bind:generated={made} bind:own={keep} bind:busy={seeking} known={s?.pictures} web={!!s?.address} />
    {#if browsing < 0}
      <div class="buttons importActions"><button class="do" disabled={busy} onclick={() => preview = undefined}>Back</button>
        <button class="do main" disabled={busy || seeking || incomplete} onclick={start}>Copy everything</button>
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
  input:not([type=checkbox]){width:100%;margin-top:7px;padding:12px 14px;border:none;border-radius:calc(12px * var(--rs));background:var(--up);font-size:16px;font-weight:400}
  small,.copyHelp{color:var(--dim);font-weight:400}
  .copyHelp{margin:5px 0 14px}
  .counts{display:flex;gap:12px;margin:8px 0 24px;color:var(--dim);font-size:14px}
  .counts>div{flex:1;background:var(--pane);border-radius:calc(14px * var(--rs));padding:14px;min-width:0}
  .counts b{display:block;color:var(--ink);font-size:24px;overflow-wrap:anywhere}
  .tally{display:grid;gap:4px;width:100%;font-size:14px}
  .tally>div{display:grid;grid-template-columns:minmax(0,1.4fr) repeat(3,minmax(0,1fr));gap:6px;align-items:center}
  .tally b{background:var(--up);border-radius:calc(10px * var(--rs));padding:8px;font-variant-numeric:tabular-nums;overflow-wrap:anywhere}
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
  .row{display:flex;align-items:center;justify-content:space-between;gap:16px;width:100%}
  .row h3{margin:0}
  .insync{margin:0 0 14px;padding:8px 12px;border-radius:calc(12px * var(--rs));background:color-mix(in srgb,#3fb950 18%,var(--up))}
  .insync.out{background:color-mix(in srgb,#d29922 22%,var(--up))}
  .row.send{margin-top:22px;padding-top:16px;border-top:1px solid var(--line)}
  .dry{margin-top:10px;width:100%}
  .how{display:block;margin-top:10px}
  .how select{display:block;margin-top:7px;padding:10px 12px;border:none;border-radius:calc(12px * var(--rs));background:var(--up);font-size:16px;max-width:100%}
  .sub{margin:22px 0 2px}
  .choices .buttons{margin-top:10px}
  .both{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:8px;width:100%}
  .both>div{background:var(--up);border-radius:calc(10px * var(--rs));padding:8px 10px;min-width:0}
  .both small{display:block}
  a.do{display:grid;place-items:center}
  @media(max-width:480px){.counts{gap:7px;font-size:13px;flex-wrap:wrap}.counts>div{padding:10px;flex-basis:40%}}
  .clips1{display:grid;gap:8px}
</style>
