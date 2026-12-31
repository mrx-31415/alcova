<script lang="ts">
  import { api, Problem, type Schemas } from './lib/api'
  import { GENDERS, ONE } from './lib/people'
  import { lookPerson, personFields } from './lib/find-details'
  import Icon from './Icon.svelte'
  import Photo from './Photo.svelte'
  import Improve from './Improve.svelte'
  import NeedsOk from './NeedsOk.svelte'
  import { app } from './lib/state.svelte'
  const stuck = $derived(app.stuck('better-picture'))
  /** One performer's details, changed by hand. Saving is one change that can be undone; a new photo is another. */
  let { p, better = $bindable(null), changed, done, close, compare }: { p: Schemas['Performer']; /** How its photo's sharper version stands, where a plugin makes one */ better?: Schemas['BetterOne'] | null; changed: () => Promise<unknown>; done: (runs: number[], p: Schemas['Performer']) => void; close: () => void; /** Shows the original and the sharper one on the page */ compare?: () => void } = $props()
  type Texts = 'name' | 'disambiguation' | 'birthdate' | 'death_date' | 'career_start' | 'career_end' | 'country' | 'ethnicity' | 'hair_color' | 'eye_color' | 'height_cm' | 'weight_kg' | 'measurements' | 'tattoos' | 'piercings' | 'details'
  const ROWS: [string, [Texts, string, string?][]][] = [
    ['', [['name', 'Name'], ['disambiguation', 'To tell apart', 'Only if someone else has the name']]],
    ['About', [['birthdate', 'Born', 'YYYY-MM-DD'], ['death_date', 'Died', 'YYYY-MM-DD'], ['country', 'Country', 'Two letters, such as SE'], ['ethnicity', 'Ethnicity'], ['career_start', 'Active from', 'Year'], ['career_end', 'Active until', 'Year, or empty while active']]],
    ['Looks', [['hair_color', 'Hair'], ['eye_color', 'Eyes'], ['height_cm', 'Height', 'cm'], ['weight_kg', 'Weight', 'kg'], ['measurements', 'Measurements', 'Such as 34C-25-36'], ['tattoos', 'Tattoos'], ['piercings', 'Piercings']]],
  ]
  const start = () => {
    const t = Object.fromEntries(ROWS.flatMap(([, r]) => r.map(([k]) => [k, p[k] == null ? '' : String(p[k])]))) as Record<Texts, string>
    return { ...t, details: p.details ?? '', gender: p.gender ?? '', breast_type: p.breast_type ?? '', aliases: [...p.aliases], links: [...p.links], tags: p.tags.map(t => ({ ...t })) }
  }
  const was = start()
  let v = $state(start()), saving = $state(false), wrong = $state(''), bad = $state(''), photo = $state<File | null>(null), shown = $state(''), alias = $state(''), link = $state('')
  let box = $state<HTMLDialogElement>()
  $effect(() => { box?.showModal() })
  $effect(() => { if (!photo) return; const u = URL.createObjectURL(photo); shown = u; return () => URL.revokeObjectURL(u) })
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)
  // Finding details: what a database says fills what is empty, and is offered beside the rest.
  let found = $state<Schemas['PersonMatch'][] | null>(null), words = $state(''), looking = $state(false), offer = $state<Schemas['PersonMatch'] | null>(null), fromMatch = $state(false), got = $state<Partial<Record<string, string>>>({})
  const theirs = (k: string) => { const x = offer?.found[k as keyof Schemas['PersonFound']]; return x == null || Array.isArray(x) ? '' : String(x) }
  async function look() {
    looking = true; wrong = ''
    try { found = await lookPerson(p.id, words.trim()) } catch (e) { wrong = (e as Error).message } finally { looking = false }
  }
  function take(m: Schemas['PersonMatch']) {
    offer = m; got = {}
    for (const k of Object.keys(personFields) as (keyof typeof personFields)[]) { const t = theirs(k); if (t && !(v[k] as string).trim()) { (v as Record<string, unknown>)[k] = t; got[k] = m.service_name } }
    for (const a of [m.found.name, ...m.found.aliases]) if (a.toLowerCase() !== v.name.trim().toLowerCase() && !v.aliases.some(x => x.toLowerCase() === a.toLowerCase())) v.aliases.push(a)
    for (const l of m.found.links) if (!v.links.includes(l)) v.links.push(l)
    fromMatch = m.has_picture && !p.picture && !photo
    found = null
  }
  const useTheirs = (k: string) => { (v as Record<string, unknown>)[k] = theirs(k); got[k] = offer!.service_name }
  const NUMBERS = ['height_cm', 'weight_kg']

  async function save() {
    saving = true; wrong = bad = ''
    const b: Record<string, unknown> = {}
    for (const k of [...ROWS.flatMap(([, r]) => r.map(([k]) => k)), 'details', 'gender', 'breast_type'] as const) {
      if (v[k] === was[k]) continue
      const x = (v[k] as string).trim()
      if (NUMBERS.includes(k)) { if (x && !/^\d+$/.test(x)) { wrong = 'Only whole numbers there'; bad = k; saving = false; return } b[k] = x ? +x : null }
      else b[k] = k === 'name' ? x : x || null
    }
    if (!same(v.aliases, was.aliases)) b.aliases = v.aliases
    if (!same(v.links, was.links)) b.links = v.links
    if (!same(v.tags.map(t => t.id), was.tags.map(t => t.id))) b.tags = v.tags.map(t => t.id)
    if (offer) { b.match = offer.id; b.photo_from_match = fromMatch && !photo }
    const runs: number[] = []
    let now = p
    try {
      if (photo) { const e = await api.upload<Schemas['PerformerEdited']>(`/performers/${p.id}/picture`, photo); if (e.run) runs.push(e.run); now = e.performer; photo = null }
      if (Object.keys(b).length) { const e = await api.change<Schemas['PerformerEdited']>(`/performers/${p.id}`, b); if (e.run) runs.push(e.run); now = e.performer }
      done(runs, now)
    } catch (e) { wrong = (e as Error).message; bad = (e as Problem).field ?? '' } finally { saving = false }
  }
  // Tags are the library's own: typing suggests them.
  let typed = $state(''), hits = $state<Schemas['Hit'][]>([]), timer = 0
  function suggest() {
    clearTimeout(timer)
    const q = typed.trim()
    if (!q) { hits = []; return }
    timer = window.setTimeout(async () => { try { const h = await api.get<Schemas['Hits']>('/search?limit=8&q=' + encodeURIComponent(q)); if (typed.trim() === q) hits = h.tags } catch { /* the next keystroke asks again */ } }, 120)
  }
  const addTag = (h: Schemas['Hit']) => { if (!v.tags.some(t => t.id === h.id)) v.tags.push({ id: h.id, name: h.name }); typed = ''; hits = [] }
  const addAlias = () => { const a = alias.trim(); if (a && !v.aliases.some(x => x.toLowerCase() === a.toLowerCase())) v.aliases.push(a); alias = '' }
  const addLink = () => { const l = link.trim(); if (l && !v.links.includes(l)) v.links.push(l); link = '' }
</script>
{#snippet field(k: Texts, name: string, hint?: string)}{@const t = theirs(k)}
  <div class="ef" class:got={got[k]} class:wrong1={bad === k}><label for="p-{k}">{name}{#if got[k]}<small>From {got[k]}</small>{/if}</label><div><input id="p-{k}" type="text" inputmode={NUMBERS.includes(k) ? 'numeric' : undefined} autocomplete="off" placeholder={hint ?? ''} bind:value={v[k]} />
    {#if t && !got[k] && t.toLowerCase() !== String(v[k]).trim().toLowerCase()}<div class="other">{offer!.service_name} says <b>{t}</b><button type="button" onclick={() => useTheirs(k)}>Use</button></div>{/if}</div></div>
{/snippet}
<dialog id="edit" class="pedit" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label="Edit performer">
  <div class="ehead"><h2>Edit performer</h2><button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    {#if p.can_look_up}<form class="lookup" onsubmit={e => { e.preventDefault(); look() }}><input aria-label="Look up" placeholder="Other words, or a link" bind:value={words} maxlength="300" autocomplete="off" /><button class="do main" disabled={looking}><Icon name="search" />{looking ? 'Looking…' : 'Find details'}</button></form>
      <p class="hint2">{words.trim() ? 'Searches the databases for these words, or opens the link.' : p.services.length ? 'Asks the databases by the entry they are linked to.' : 'Searches the databases by their name.'}</p>{/if}
    {#if found}<div class="cands">{#each found as m (m.id)}<div class="cand"><span class="photo">{#if m.has_picture}<img src="/api/v1/matches/{m.id}/picture" alt="" loading="lazy" />{/if}</span>
      <div><b>{m.found.name}{#if m.found.disambiguation} <small>({m.found.disambiguation})</small>{/if}</b><small>{[m.linked ? `Linked at ${m.service_name}` : m.service_name, m.found.birthdate?.slice(0, 4), m.found.country, m.found.aliases.slice(0, 3).join(', ')].filter(Boolean).join(' · ')}</small>{#if m.page}<a class="lnk" href={m.page} target="_blank" rel="noreferrer noopener">Their page</a>{/if}</div>
      <button class="do" type="button" onclick={() => take(m)}>Use this</button></div>{:else}<p class="mock">Nothing found. Try other words, or paste a link to their page.</p>{/each}</div>{/if}
    {#if offer}<p class="mock got1"><Icon name="check" />Filled in what was empty from {offer.service_name}. Check it, then save.</p>{/if}
    <div class="epic"><span class="photo">{#if shown}<img src={shown} alt="" />{:else if fromMatch && offer}<img src="/api/v1/matches/{offer.id}/picture" alt="" />{:else}<Photo name={v.name || p.name} hash={p.picture} sizes="104px" />{/if}</span>
      <div>{#if fromMatch && offer && !photo}<small>From {offer.service_name}</small><button class="lnk" type="button" onclick={() => (fromMatch = false)}>Keep my own</button>{:else if offer?.has_picture && !photo}<button class="lnk" type="button" onclick={() => (fromMatch = true)}>Use the photo from {offer.service_name}</button>{/if}<label class="do"><input type="file" accept="image/*" hidden onchange={e => (photo = e.currentTarget.files?.[0] ?? null)} />{p.picture || photo ? 'Another photo' : 'Add a photo'}</label>{#if photo}<small>{photo.name}</small><button class="lnk" type="button" onclick={() => (photo = null)}>Keep the old one</button>{:else if better && p.picture && !fromMatch}<Improve bind:one={better} id={p.id} place="edit" {changed} began={() => { if (JSON.stringify(v) === JSON.stringify(was)) close() }} compare={compare && JSON.stringify(v) === JSON.stringify(was) ? () => { close(); compare() } : undefined} />{/if}{#if stuck && p.picture && !photo && !fromMatch}<NeedsOk of={stuck} />{/if}</div></div>
    {#each ROWS as [group, rows] (group)}{#if group}<h3 class="egroup">{group}</h3>{/if}
      {#each rows as [k, name, hint] (k)}{@render field(k, name, hint)}{/each}
      {#if group === ''}
        <div class="ef" class:wrong1={bad === 'aliases'}><label for="p-aliases">Other names</label><div><div class="cf">{#each v.aliases as a, i (a)}<span class="ec"><span>{a}</span><button type="button" aria-label="Remove {a}" onclick={() => v.aliases.splice(i, 1)}><Icon name="close" /></button></span>{/each}
          <input id="p-aliases" type="text" placeholder="Add" autocomplete="off" bind:value={alias} onkeydown={e => { if (e.key === 'Enter') { e.preventDefault(); addAlias() } }} onblur={addAlias} /></div></div></div>
        <div class="ef" class:wrong1={bad === 'gender'}><label for="p-gender">Gender</label><div><select id="p-gender" bind:value={v.gender}><option value="">Not known</option>{#each GENDERS as [g] (g)}<option value={g}>{ONE[g]}</option>{/each}</select>{#if got.gender}<small class="hint2">From {got.gender}</small>{/if}</div></div>
      {/if}
      {#if group === 'Looks'}<div class="ef" class:wrong1={bad === 'breast_type'}><label for="p-bt">Breasts</label><div class="seg" role="group" aria-label="Breasts" id="p-bt">{#each [['', 'Not known'], ['Natural', 'Natural'], ['Fake', 'Fake']] as [k, t] (k)}<button type="button" aria-pressed={v.breast_type === k} onclick={() => (v.breast_type = k)}>{t}</button>{/each}</div>{#if got.breast_type}<small class="hint2">From {got.breast_type}</small>{/if}</div>{/if}
    {/each}
    <h3 class="egroup">More</h3>
    <div class="ef" class:wrong1={bad === 'details'}><label for="p-details">About</label><div><textarea id="p-details" rows="4" bind:value={v.details}></textarea></div></div>
    <div class="ef" class:wrong1={bad === 'tags'}><label for="p-tags">Tags</label><div><div class="cf">{#each v.tags as t, i (t.id)}<span class="ec"><span>{t.name}</span><button type="button" aria-label="Remove {t.name}" onclick={() => v.tags.splice(i, 1)}><Icon name="close" /></button></span>{/each}
      <input id="p-tags" type="text" placeholder="Add" autocomplete="off" bind:value={typed} oninput={suggest} onkeydown={e => { if (e.key === 'Enter') { e.preventDefault(); if (hits[0]) addTag(hits[0]) } }} /></div>
      {#if typed.trim()}<div class="sug">{#each hits as h (h.id)}<button type="button" onclick={() => addTag(h)}>{h.name}{#if h.also}<i>{h.also}</i>{/if}</button>{:else}<small class="hint2">No tag has that name</small>{/each}</div>{/if}</div></div>
    <div class="ef" class:wrong1={bad === 'links'}><label for="p-links">Links</label><div><div class="cf">{#each v.links as l, i}<span class="ec"><span>{l.replace(/^https?:\/\/(www\.)?/, '')}</span><button type="button" aria-label="Remove {l}" onclick={() => v.links.splice(i, 1)}><Icon name="close" /></button></span>{/each}
      <input id="p-links" type="url" placeholder="Paste a link" autocomplete="off" bind:value={link} onkeydown={e => { if (e.key === 'Enter') { e.preventDefault(); addLink() } }} onblur={addLink} /></div></div></div>
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot"><small></small><button class="do" type="button" onclick={close}>Cancel</button><button class="do main" disabled={saving} onclick={save}>{saving ? 'Saving…' : 'Save'}</button></div>
</dialog>
