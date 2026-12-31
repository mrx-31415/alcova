<script module lang="ts">
  type Pick = Schemas['Pick']
  type Item = { pick: Pick; name: string; picture?: string | null; got?: string; fresh?: boolean }
  type Texts = 'title' | 'date' | 'code' | 'director' | 'details'
  type Values = Record<Texts, string> & { studio: Item | null; performers: Item[]; tags: Item[]; links: string[] }
  /** What is in the window but not saved yet. */
  export type Draft = { was: Values; v: Values; got: Partial<Record<Texts | 'studio', string>>; offer: Schemas['Candidate'] | null; cover: boolean; found: Schemas['Looked'] | null; words: string; typed: Record<string, string>; link: string }
</script>
<script lang="ts">
  import { api, Problem, type Schemas } from './lib/api'
  import { lookScene, sceneTexts, sceneTitle } from './lib/find-details'
  import { untrack } from 'svelte'
  import { demo } from './lib/demo.svelte'
  import { tried } from './lib/tour.svelte'
  import { show } from './lib/way'
  import Icon from './Icon.svelte'
  import Match from './Match.svelte'
  import Photo from './Photo.svelte'
  import Picture from './Picture.svelte'
  import Improve from './Improve.svelte'
  import NeedsOk from './NeedsOk.svelte'
  import { app } from './lib/state.svelte'
  const stuck = $derived(app.stuck('better-picture'))
  /** One scene's details, changed by hand or filled in from a database. Empty fields take what was found; where there is
   *  something already, what was found is only offered beside it. */
  let { s, better = $bindable(null), changed = async () => {}, ask, done, close, compare, draft, help }: { s: Schemas['Scene']; /** How its cover's sharper version stands, where a plugin makes one */ better?: Schemas['BetterOne'] | null; changed?: () => Promise<unknown>; ask: boolean; done: (e: Schemas['Edited']) => void; close: () => void; /** Shows the original and the sharper one on the page */ compare?: () => void; /** What was changed before help was opened */ draft?: Draft | null; /** Opens help, and is given what was changed so far */ help?: (d: Draft) => void } = $props()
  const TEXTS: [Texts, string, boolean][] = [['title', 'Title', false], ['date', 'Released', false], ['details', 'About', true], ['code', 'Code', false], ['director', 'Director', false]]
  const start = (): Values => ({
    title: sceneTitle(s), date: s.date ?? '', code: s.code ?? '', director: s.director ?? '', details: s.details ?? '',
    studio: s.studio ? { pick: s.studio.id, name: s.studio.name } : null, performers: s.cast.map(p => ({ pick: p.id, name: p.name, picture: p.picture }) as Item),
    tags: s.tags.map(t => ({ pick: t.id, name: t.name }) as Item), links: [...s.links],
  })
  const kept = untrack(() => draft)
  const was = kept?.was ?? start()
  let v = $state(kept?.v ?? start()), got = $state<Draft['got']>(kept?.got ?? {}), offer = $state<Draft['offer']>(kept?.offer ?? null), cover = $state(kept?.cover ?? false)
  let found = $state<Draft['found']>(kept?.found ?? null), words = $state(kept?.words ?? ''), looking = $state(false), saving = $state(false), wrong = $state(''), bad = $state('')
  let box = $state<HTMLDialogElement>(), why = $state<HTMLButtonElement>()
  $effect(() => { if (box) { show(box, untrack(() => !!demo.edit)); if (kept) why?.focus() } })
  // In help, whoever is added when nobody chose them.
  $effect(() => { const p = demo.edit?.who; if (p) untrack(() => add('performers', { pick: p.id, name: p.name, picture: p.picture })) })

  async function look(w?: string) {
    looking = true; wrong = ''
    try { found = await lookScene(s.id, w) } catch (e) { wrong = (e as Error).message } finally { looking = false }
  }
  const none = (x: unknown) => x == null || x === '' || (Array.isArray(x) && !x.length)
  /** Fills what is empty from a match, and keeps the rest of it to offer. */
  function take(m: Schemas['Candidate']) {
    offer = m; got = {}
    const from = m.service, their = sceneTexts(m)
    for (const [k] of TEXTS) if (none(v[k]) && their[k]) { v[k] = their[k]!; got[k] = from }
    const st = m.more.studio
    if (!v.studio && st) { v.studio = st.here ? { pick: st.here.id, name: st.here.name, got: from } : { pick: { found: st.id }, name: st.name, got: from, fresh: true }; got.studio = from }
    for (const p of m.performers) {
      if (p.state === 'left') continue
      // Someone with that name who is here is taken, rather than a second one.
      const here = p.here[0], item: Item = here ? { pick: here.id, name: here.name, got: from } : { pick: { found: p.id }, name: p.name, got: from, fresh: true }
      if (!v.performers.some(x => same(x.pick, item.pick) || x.name.toLowerCase() === item.name.toLowerCase())) v.performers.push(item)
    }
    for (const t of m.more.tags) if (t.here && !v.tags.some(x => x.pick === t.here!.id)) v.tags.push({ pick: t.here.id, name: t.here.name, got: from })
    for (const l of m.more.links) if (!v.links.includes(l)) v.links.push(l)
    cover = m.has_picture && !s.cover
    found = null
  }
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)
  const undoField = (k: Texts) => { v[k] = (was[k] ?? '') as string; delete got[k] }
  const their = (k: Texts) => offer && sceneTexts(offer)[k]

  async function save() {
    if (demo.edit) return tried()
    saving = true; wrong = bad = ''
    const b: Record<string, unknown> = {}
    for (const [k] of TEXTS) if ((v[k] ?? '') !== (was[k] ?? '')) b[k] = v[k] || null
    if (!same(v.studio?.pick ?? null, was.studio?.pick ?? null)) b.studio = v.studio?.pick ?? null
    for (const k of ['performers', 'tags'] as const) if (!same(v[k].map(x => x.pick), was[k].map(x => x.pick))) b[k] = v[k].map(x => x.pick)
    if (!same(v.links, was.links)) b.links = v.links
    if (offer) { b.match = offer.id; b.cover_from_match = cover }
    try { done(await api.change<Schemas['Edited']>(`/scenes/${s.id}`, b)) } catch (e) { wrong = (e as Error).message; bad = (e as Problem).field ?? '' } finally { saving = false }
  }
  const fresh = $derived(v.performers.filter(p => p.fresh).length)

  // Typing in a list field suggests what the library has, and offers the words as something new.
  let typed = $state<Record<string, string>>(kept?.typed ?? {}), hits = $state<Record<string, Schemas['Hit'][]>>({}), timer = 0
  const LISTS = { performers: 'performers', tags: 'tags', studio: 'studios' } as const
  function suggest(k: keyof typeof LISTS) {
    clearTimeout(timer)
    const q = (typed[k] ?? '').trim()
    if (!q) { hits[k] = []; return }
    timer = window.setTimeout(async () => { try { const h = await api.get<Schemas['Hits']>('/search?limit=8&q=' + encodeURIComponent(q)); if ((typed[k] ?? '').trim() === q) hits[k] = h[LISTS[k]] } catch { /* the next keystroke asks again */ } }, 120)
  }
  function add(k: keyof typeof LISTS, item: Item) {
    if (k === 'studio') v.studio = item
    else if (!v[k].some(x => same(x.pick, item.pick))) v[k].push(item)
    typed[k] = ''; hits[k] = []
  }
  const exact = (k: keyof typeof LISTS) => (hits[k] ?? []).some(h => h.name.toLowerCase() === (typed[k] ?? '').trim().toLowerCase())
  const drop = (k: 'performers' | 'tags', i: number) => v[k].splice(i, 1)
  let link = $state(kept?.link ?? '')
</script>
{#snippet chips(k: keyof typeof LISTS, items: Item[], one: boolean)}
  <div class="cf">
    {#each items as x, i (JSON.stringify(x.pick))}<span class="ec" class:got={x.got}>{#if k === 'performers'}<Photo name={x.name} hash={x.picture} sizes="32px" />{/if}<span>{x.name}</span>{#if x.fresh}<em>new</em>{/if}<button type="button" aria-label="Remove {x.name}" onclick={() => (k === 'studio' ? (v.studio = null) : drop(k, i))}><Icon name="close" /></button></span>{/each}
    {#if !one || !items.length}<input id="e-{k}" type="text" aria-label="Add to {k}" placeholder={one ? 'Studio' : 'Add'} autocomplete="off" bind:value={typed[k]} oninput={() => suggest(k)} onkeydown={e => { if (e.key === 'Enter') { e.preventDefault(); const h = hits[k]?.[0]; const q = (typed[k] ?? '').trim(); if (h && h.name.toLowerCase() === q.toLowerCase()) add(k, { pick: h.id, name: h.name, picture: h.picture }); else if (q) add(k, { pick: { name: q }, name: q, fresh: true }) } }} />{/if}
  </div>
  {#if typed[k]?.trim()}<div class="sug">{#each hits[k] ?? [] as h (h.id)}<button type="button" onclick={() => add(k, { pick: h.id, name: h.name, picture: h.picture })}>{h.name}{#if h.also}<i>{h.also}</i>{/if}</button>{/each}{#if !exact(k)}<button type="button" onclick={() => add(k, { pick: { name: typed[k].trim() }, name: typed[k].trim(), fresh: true })}>Add “{typed[k].trim()}” as new</button>{/if}</div>{/if}
{/snippet}
<dialog id="edit" bind:this={box} oncancel={e => { e.preventDefault(); close() }} aria-label="Edit scene">
  <div class="ehead"><h2>Edit scene</h2>{#if help}<button class="help6" bind:this={why} disabled={saving} aria-label="Help with editing a scene" title="Help with editing a scene" onclick={() => help($state.snapshot({ was, v, got, offer, cover, found, words, typed, link }) as Draft)}>?</button>{/if}<button class="ex" aria-label="Close" onclick={close}><Icon name="close" /></button></div>
  <div class="ebody">
    {#if ask}<form class="lookup" onsubmit={e => { e.preventDefault(); look(words.trim() || undefined) }}><input aria-label="Look up" placeholder="Other words, or a link" bind:value={words} maxlength="300" autocomplete="off" /><button class="do main" disabled={looking}><Icon name="search" />{looking ? 'Looking…' : 'Find details'}</button></form>
      <p class="hint2">{words.trim() ? 'Searches the databases for these words, or opens the link.' : 'Asks the databases by the file itself, or by the one it is linked to.'}</p>{/if}
    {#if found}<div class="cands">{#each found.matches as m (m.id)}<Match {m} length={s.duration} label="Use this" use={() => take(m)} />{:else}<p class="mock">Nothing found. Try other words, or paste a link to the scene.</p>{/each}</div>{/if}
    {#if offer}<p class="mock got1"><Icon name="check" />Filled in what was empty from {offer.service}. Check it, then save.</p>{/if}
    <div class="epic is-scene"><span class="pic">{#if cover && offer}<img src="/api/v1/matches/{offer.id}/picture" alt="" />{:else if s.cover}<Picture hash={s.cover} sizes="200px" />{/if}</span>
      <div>{#if cover && offer}<small>From {offer.service}</small><button class="lnk" type="button" onclick={() => (cover = false)}>Keep my own</button>{:else if offer?.has_picture}<button class="lnk" type="button" onclick={() => (cover = true)}>Use the picture from {offer.service}</button>{/if}{#if better && s.cover && !cover}<Improve bind:one={better} id={s.id} of="scene" place="edit" {changed} began={() => { if (JSON.stringify(v) === JSON.stringify(was)) close() }} compare={compare && JSON.stringify(v) === JSON.stringify(was) ? () => { close(); compare() } : undefined} />{/if}{#if stuck && s.cover && !cover}<NeedsOk of={stuck} />{/if}</div></div>
    {#each TEXTS as [k, name, long] (k)}{@const t = their(k)}
      <div class="ef" class:got={got[k]} class:wrong1={bad === k}><label for="e-{k}">{name}{#if got[k]}<small>From {got[k]}</small>{/if}</label>
        <div>{#if long}<textarea id="e-{k}" rows="4" bind:value={v[k]}></textarea>{:else}<input id="e-{k}" type="text" autocomplete="off" placeholder={k === 'date' ? 'YYYY-MM-DD' : ''} bind:value={v[k]} />{/if}
          {#if got[k]}<button class="undo" type="button" onclick={() => undoField(k)}>Undo</button>{/if}
          {#if t && !got[k] && t !== v[k]}<div class="other">{offer!.service} says <b>{t}</b><button type="button" onclick={() => { v[k] = t; got[k] = offer!.service }}>Use</button></div>{/if}</div></div>{/each}
    <div class="ef" class:got={got.studio} class:wrong1={bad === 'studio'}><label for="e-studio">Studio{#if got.studio}<small>From {got.studio}</small>{/if}</label><div>{@render chips('studio', v.studio ? [v.studio] : [], true)}</div></div>
    <div class="ef" class:wrong1={bad === 'performers'}><label for="e-performers">Performers</label><div>{@render chips('performers', v.performers, false)}</div></div>
    <div class="ef" class:wrong1={bad === 'tags'}><label for="e-tags">Tags</label><div>{@render chips('tags', v.tags, false)}{#if offer?.other_tags}<small class="hint2">{offer.other_tags === 1 ? "1 tag you don't have is" : `${offer.other_tags} tags you don't have are`} left out</small>{/if}</div></div>
    <div class="ef" class:wrong1={bad === 'links'}><label for="e-links">Links</label><div><div class="cf">{#each v.links as l, i}<span class="ec"><span>{l.replace(/^https?:\/\/(www\.)?/, '')}</span><button type="button" aria-label="Remove {l}" onclick={() => v.links.splice(i, 1)}><Icon name="close" /></button></span>{/each}
      <input id="e-links" type="url" placeholder="Paste a link" autocomplete="off" bind:value={link} onkeydown={e => { if (e.key === 'Enter') { e.preventDefault(); const l = link.trim(); if (l && !v.links.includes(l)) v.links.push(l); link = '' } }} /></div></div></div>
    {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
  </div>
  <div class="efoot"><small>{s.file?.path.split('/').pop() ?? ''}</small><button class="do" type="button" onclick={close}>Cancel</button><button class="do main" disabled={saving} onclick={save}>{saving ? 'Saving…' : fresh ? `Save and add ${fresh === 1 ? 'a performer' : `${fresh} performers`}` : 'Save'}</button></div>
</dialog>
