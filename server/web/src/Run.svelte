<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { ago, day, num } from './lib/format'
  import Editor from './Editor.svelte'
  import Icon from './Icon.svelte'
  import Photo from './Photo.svelte'
  import Picture from './Picture.svelte'
  /** One run's results: what became of each scene, with Undo and Edit for each. */
  let { id }: { id: number } = $props()
  const STATES: [string, string][] = [['', 'All'], ['changed', 'Changed'], ['suggested', 'Suggestions'], ['current', 'Up to date'], ['nothing', 'Nothing found'], ['undone', 'Undone']]
  const FIELDS: Record<string, string> = { scenes: 'Scenes', moments: 'Moments', category: 'Category', parents: 'Above it', children: 'Below it', services: 'Linked to', picture: 'Photo', name: 'Name', disambiguation: 'To tell apart', aliases: 'Other names', gender: 'Gender', birthdate: 'Born', death_date: 'Died', country: 'Country', ethnicity: 'Ethnicity', career_start: 'Active from', career_end: 'Active until', hair_color: 'Hair', eye_color: 'Eyes', height_cm: 'Height', weight_kg: 'Weight', measurements: 'Measurements', breast_type: 'Breasts', tattoos: 'Tattoos', piercings: 'Piercings', title: 'Title', merged: 'Merged in', date: 'Released', production_date: 'Made', studio: 'Studio', performers: 'Performers', tags: 'Tags', details: 'About', code: 'Code', director: 'Director', cover: 'Cover', links: 'Links', organized: 'Organized' }
  let r = $state<Schemas['Report'] | null>(null), only = $state(''), wrong = $state(''), busy = $state(0), editing = $state<Schemas['Scene'] | null>(null), more = $state(false)
  async function read(keep = false) {
    try {
      const x = await api.get<Schemas['Report']>(`/runs/${id}?limit=${keep && r ? Math.max(60, r.scenes.length, r.people.length) : 60}${only ? `&state=${only}` : ''}`)
      r = x; wrong = ''
    } catch (e) { wrong = (e as Error).message }
  }
  $effect(() => { void id; void only; read() })
  async function further() {
    if (!r) return
    more = true
    try { const x = await api.get<Schemas['Report']>(`/runs/${id}?offset=${Math.max(r.scenes.length, r.people.length)}&limit=60${only ? `&state=${only}` : ''}`); r = { ...r, scenes: [...r.scenes, ...x.scenes], people: [...r.people, ...x.people] } } finally { more = false }
  }
  async function undo(scene?: number, person?: number) {
    busy = scene ?? (person ? -person - 1 : -1)
    try { await api.post(`/runs/${id}/undo`, scene ? { scenes: [scene] } : person ? { performers: [person] } : {}); await read(true) } catch (e) { wrong = (e as Error).message } finally { busy = 0 }
  }
  async function edit(scene: number) { try { editing = await api.get<Schemas['Scene']>('/scenes/' + scene) } catch (e) { wrong = (e as Error).message } }
  const n = (k: string) => (!r ? 0 : k === '' ? r.run.counts.changed + r.run.counts.suggested + r.run.counts.nothing + r.run.counts.undone + r.run.counts.current : r.run.counts[k as keyof Schemas['Counts']])
  const label = (s: string) => ({ made: 'Made', merged: 'Merged', deleted: 'Deleted', changed: 'Changed', suggested: 'Suggestions', nothing: 'Nothing found', undone: 'Undone', current: 'Up to date' })[s] ?? s
</script>
<div class="head"><a class="sback chback" href="#/changes" aria-label="All changes"><Icon name="back" /></a><h1 class="rname">{r?.run.name ?? 'Changes'}</h1></div>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#if r}
  <p class="hint2 chint">{ago(r.run.at)}{r.run.by ? ` by ${r.run.by}` : ''}{r.run.undone ? ' · all of it was undone' : ''}</p>
  <div class="chtop">
    <div class="seg wrap" role="group" aria-label="Show">{#each STATES.filter(([k]) => k === '' || n(k)) as [k, t] (k)}<button aria-pressed={only === k} onclick={() => (only = k)}>{t} <span class="cn">{num(n(k))}</span></button>{/each}</div>
    {#if r.run.counts.changed}<button class="do" disabled={busy !== 0} onclick={() => undo()}>Undo all</button>{/if}
  </div>
  {#if r.run.copy}{@const k = r.run.copy}<p class="chmade"><b>{r.run.undone ? 'Was brought from Stash' : 'Brought from Stash'}</b> {num(k.scenes.new)} new scenes, {num(k.performers.new)} performers, {num(k.studios.new)} studios, {num(k.tags.new)} tags and {num(k.moments.new)} moments. {num(k.scenes.existing)} scenes that were here already got what they lacked. Undo takes all of it away.</p>{/if}
  {#if r.made.length}<p class="chmade"><b>Made in this run</b> {r.made.map(m => m.name).join(', ')}</p>{/if}
  <div class="chs">{#each r.scenes as x (x.scene.id)}
    <article class="chc" data-state={x.state}>
      <a class="chpic" href="#/scene/{x.scene.id}" aria-label={x.scene.title}>{#if x.scene.cover}<Picture hash={x.scene.cover} sizes="160px" />{/if}</a>
      <div class="chb">
        <div class="cht"><a href="#/scene/{x.scene.id}"><b>{x.scene.title}</b></a><span class="chst {x.state}">{label(x.state)}</span></div>
        <small class="chsub">{[x.scene.studio?.name, x.scene.date ? day(x.scene.date) : ''].filter(Boolean).join(' · ')}{#each x.matched as m (m.service)} · {#if m.page}<a href={m.page} target="_blank" rel="noreferrer">Matched at {m.service}</a>{:else}Matched at {m.service}{/if}{/each}</small>
        {#if x.changes.length}<dl class="chf">{#each x.changes as c (c.field)}<div><dt>{FIELDS[c.field] ?? c.field.replace(/^custom:/, '')}</dt><dd>
          {#if c.field === 'cover'}{c.before ? 'Replaced' : 'Added'}
          {:else if c.added.length || c.removed.length}{#each c.added as a (a)}<span class="chip1 add">+ {a}</span>{/each}{#each c.removed as a (a)}<span class="chip1 rem">− {a}</span>{/each}
          {:else}{@const show = (v: string | null | undefined) => (v && (c.field === 'date' || c.field === 'production_date') ? day(v) : v)}{#if c.before}<s>{show(c.before)}</s> → {/if}<span class="chnew">{show(c.after) ?? 'emptied'}</span>{/if}
          {#if c.from}<small> · from {c.from}</small>{/if}</dd></div>{/each}</dl>{/if}
        {#if x.state === 'suggested'}<p class="chnote">Not certain enough to fill in. Its page shows what was found.</p>{:else if x.state === 'nothing'}<p class="chnote">No database knew this file.</p>{:else if x.state === 'undone'}<p class="chnote">Put back as it was.</p>{/if}
        <div class="chact">
          {#if x.state === 'changed'}<button class="do" disabled={busy !== 0} onclick={() => undo(x.scene.id)}>{busy === x.scene.id ? 'Undoing…' : 'Undo'}</button>{/if}
          {#if x.state === 'suggested'}<a class="do" href="#/scene/{x.scene.id}">Choose</a>{/if}
          <button class="do" onclick={() => edit(x.scene.id)}><Icon name="pen" />Edit</button>
        </div>
      </div>
    </article>{:else}{#if !r.people.length}<p class="mock">None here.</p>{/if}{/each}
    {#each r.people as x (x.id)}
    <article class="chc chp" data-state={x.state}>
      <a class="chpic" href="#/performer/{x.id}" aria-label={x.name}><Photo name={x.name} hash={x.picture} sizes="90px" /></a>
      <div class="chb">
        <div class="cht"><a href="#/performer/{x.id}"><b>{x.name}</b></a><span class="chst {x.state}">{label(x.state)}</span></div>
        {#if x.matched.length}<small class="chsub">{#each x.matched as m, i (m.service)}{i ? ' · ' : ''}{#if m.page}<a href={m.page} target="_blank" rel="noreferrer">Matched at {m.service}</a>{:else}Matched at {m.service}{/if}{/each}</small>{/if}
        {#if x.changes.length}<dl class="chf">{#each x.changes as c (c.field)}<div><dt>{FIELDS[c.field] ?? c.field.replace(/^custom:/, '')}</dt><dd>
          {#if c.field === 'picture'}{c.before ? 'Replaced' : 'Added'}
          {:else if c.added.length || c.removed.length}{#each c.added as a (a)}<span class="chip1 add">+ {a}</span>{/each}{#each c.removed as a (a)}<span class="chip1 rem">− {a}</span>{/each}
          {:else}{#if c.before}<s>{c.before}</s> → {/if}<span class="chnew">{c.after ?? 'emptied'}</span>{/if}
          {#if c.from}<small> · from {c.from}</small>{/if}</dd></div>{/each}</dl>{/if}
        {#if x.state === 'suggested'}<p class="chnote">Not certain enough to fill in. Their editor shows who was found.</p>{:else if x.state === 'nothing'}<p class="chnote">No database knew this name.</p>{:else if x.state === 'undone'}<p class="chnote">Put back as it was.</p>{:else if x.state === 'current'}<p class="chnote">Found, and already as the database says.</p>{/if}
        <div class="chact">
          {#if x.state === 'changed'}<button class="do" disabled={busy !== 0} onclick={() => undo(undefined, x.id)}>{busy === -x.id - 1 ? 'Undoing…' : 'Undo'}</button>{/if}
          <a class="do" href="#/performer/{x.id}"><Icon name="pen" />{x.state === 'suggested' ? 'Choose' : 'Open'}</a>
        </div>
      </div>
    </article>{/each}</div>
  {#each r.tags as x (x.id)}
    <article class="chc chtag" data-state={x.state}>
      <div class="chb">
        <div class="cht">{#if x.state === 'changed'}<a href="#/tag/{x.id}"><b>{x.name}</b></a>{:else}<b>{x.name}</b>{/if}<span class="chst {x.state === 'merged' || x.state === 'deleted' ? 'changed' : x.state}">{label(x.state)}</span></div>
        {#if x.into}<small class="chsub">Into {x.into}</small>{/if}
        {#if x.matched.length}<small class="chsub">{#each x.matched as m, i (m.service)}{i ? ' · ' : ''}{#if m.page}<a href={m.page} target="_blank" rel="noreferrer">Linked at {m.service}</a>{:else}Linked at {m.service}{/if}{/each}</small>{/if}
        {#if x.changes.length}<dl class="chf">{#each x.changes as c (c.field)}<div><dt>{FIELDS[c.field] ?? c.field.replace(/^custom:/, '')}</dt><dd>
          {#if c.added.length || c.removed.length}{#each c.added as a (a)}<span class="chip1 add">+ {a}</span>{/each}{#each c.removed as a (a)}<span class="chip1 rem">− {a}</span>{/each}
          {:else}{#if c.before}<s>{c.before}</s> → {/if}<span class="chnew">{c.after ?? 'emptied'}</span>{/if}</dd></div>{/each}</dl>{/if}
        {#if x.state === 'undone'}<p class="chnote">Put back as it was.</p>{/if}
      </div>
    </article>{/each}
  {#each r.collections as x (x.id)}
    <article class="chc chtag" data-state={x.state}>
      <div class="chb">
        <div class="cht">{#if x.state === 'changed' || x.state === 'made'}<a href="#/collection/{x.id}"><b>{x.name}</b></a>{:else}<b>{x.name}</b>{/if}<span class="chst {x.state === 'undone' ? x.state : 'changed'}">{label(x.state)}</span></div>
        {#if x.changes.length}<dl class="chf">{#each x.changes as c (c.field)}<div><dt>{FIELDS[c.field] ?? c.field.replace(/^custom:/, '')}</dt><dd>
          {#if c.field === 'scenes'}{#if x.moved}<span class="chnew">In another order</span>{/if}{#each c.added as a, i (i)}<span class="chip1 add">+ {a}</span>{/each}{#if x.added > c.added.length}<small>and {num(x.added - c.added.length)} more</small>{/if}{#each c.removed as a, i (i)}<span class="chip1 rem">− {a}</span>{/each}{#if x.removed > c.removed.length}<small>and {num(x.removed - c.removed.length)} more</small>{/if}
          {:else}{#if c.before}<s>{c.before}</s> → {/if}<span class="chnew">{c.after ?? 'emptied'}</span>{/if}</dd></div>{/each}</dl>{/if}
        {#if x.state === 'undone'}<p class="chnote">Put back as it was.</p>{/if}
      </div>
    </article>{/each}
  {#if r.scenes.length < r.total || r.people.length < r.people_total}<button class="do more1" disabled={more} onclick={further}>Show more ({num(r.total - r.scenes.length + r.people_total - r.people.length)})</button>{/if}
{/if}
{#if editing}<Editor s={editing} ask={editing.services.length + editing.unknown_to.length > 0} close={() => (editing = null)} done={() => { editing = null; read(true) }} />{/if}
<style>
  .rname { flex: 1; min-width: 0; white-space: normal; overflow-wrap: anywhere; }
</style>
