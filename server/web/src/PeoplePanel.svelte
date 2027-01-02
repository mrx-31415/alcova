<script lang="ts">
  import SavedFilters from './SavedFilters.svelte'
  import { api, type Schemas } from './lib/api'
  import { CUPS } from './lib/filter'
  import { num } from './lib/format'
  import { GENDERS, hidden } from './lib/people'
  import { body, has, keep, LACKS, people, type Details, type Range } from './lib/people.svelte'
  import { clearPeople, country, peopleParts, tagNames } from './lib/picked.svelte'
  import { app } from './lib/state.svelte'
  import Condition, { owned, type Place } from './Condition.svelte'
  import { tests } from './lib/conditions'
  import { fold } from './lib/folds.svelte'
  import Chips, { onwards } from './Chips.svelte'
  import Fold from './Fold.svelte'
  import TheirScenes from './TheirScenes.svelte'
  import Icon from './Icon.svelte'
  /** The filters of the list of performers, where the scenes have theirs: everything about them. */
  let { total }: { total: number | null } = $props()
  let facets = $state<Schemas['PeopleFacets'] | null>(null), all = $state<Record<string, boolean>>({})
  $effect(() => { api.get<Schemas['PeopleFacets']>('/performers/facets').then(f => { facets = f; for (const t of f.tags) tagNames[t.id] = t.name }).catch(() => {}) })
  const shown = $derived<string[]>(people.who ?? GENDERS.map(([g]) => g as string).filter(g => !hidden().includes(g)))
  function who(g: string, on: boolean) {
    const next = on ? [...shown, g] : shown.filter(x => x !== g)
    const mine: string[] = GENDERS.map(([g]) => g as string).filter(g => !hidden().includes(g))
    people.who = next.length === mine.length && next.every(x => mine.includes(x)) ? null : next
    keep()
  }
  type Ranges = 'age' | 'photo_size' | 'height_cm' | 'weight_kg' | 'bust' | 'cup' | 'waist' | 'hips' | 'scenes' | 'rating' | 'sparks' | 'active'
  type Lists = 'breast_type' | 'breasts' | 'butt' | 'shape' | 'build' | 'hair' | 'eyes' | 'ethnicity' | 'country' | 'missing'
  type Yes = 'tattoos' | 'piercings' | 'alive' | 'linked' | 'photo'
  let pause: ReturnType<typeof setTimeout>
  const typing = (k: Ranges, end: 'from' | 'to', v: string, times = 1) => { clearTimeout(pause); pause = setTimeout(() => put(k, end, v, times), 450) }
  function put(k: Ranges, end: 'from' | 'to', v: string, times = 1) {
    clearTimeout(pause)
    const r: Range = { ...(people.f[k] ?? {}) }
    if (v.trim() === '' || !Number.isFinite(+v)) delete r[end]; else r[end] = +v * times
    if (k === 'photo_size') return photoSize(r)
    people.f = { ...people.f, [k]: r }; keep()
  }
  function photoSize(range?: Range, status?: 'unknown' | 'missing') {
    clearTimeout(pause)
    const f = { ...people.f }
    delete f.photo_size_unknown
    if (f.photo === false || status) delete f.photo
    delete f.photo_size
    if (range) f.photo_size = range
    if (status === 'unknown') f.photo_size_unknown = true
    if (status === 'missing') f.photo = false
    people.f = f; keep()
  }
  function flip(k: Lists, v: string) {
    const now = people.f[k] ?? [], next = now.some(x => x.toLowerCase() === v.toLowerCase()) ? now.filter(x => x.toLowerCase() !== v.toLowerCase()) : [...now, v]
    people.f = { ...people.f, [k]: next }; keep()
  }
  function tag(id: number) { const now = people.f.tags ?? []; people.f = { ...people.f, tags: now.includes(id) ? now.filter(x => x !== id) : [...now, id] }; keep() }
  function yes(k: Yes, v: boolean | undefined) { const f: Details = { ...people.f }; if (v === undefined) delete f[k]; else f[k] = v; people.f = f; keep() }
  const value = (k: Ranges, end: 'from' | 'to', times = 1) => { const v = people.f[k]?.[end]; return v == null ? '' : String(v / times) }
  const on = (k: Lists, v: string) => (people.f[k] ?? []).some(x => x.toLowerCase() === v.toLowerCase())
  // Custom fields are asked about the way scenes are, when anyone has some.
  let named = $state(false)
  $effect(() => { void app.revision; owned('performer').then(l => (named = l.length > 0)).catch(() => {}) })
  const own: Place = {
    load: () => owned('performer'), key: 'custom:', list: () => people.f.custom ?? [], put: l => { people.f = { ...people.f, custom: l }; keep() },
    count: l => api.post<Schemas['People']>('/performers/query', { ...body(), custom: tests(l), limit: 0 }).then(r => r.total),
  }
  type Item = { value: string; name: string; count?: number }
  type Way = { range: [min: number, max: number, times?: number] } | { cups: true } | { picks: Item[] } | { three: [yes: string, no: string] } | { who: true } | { loved: true }
  /** `as`: other words people look for it with */
  type Control = { key: string; name: string; as?: string } & Way
  const words = (...l: string[]): Item[] => l.map(x => ({ value: x, name: x })), counted = (l?: { value: string; count?: number }[], name = (v: string) => v): Item[] => (l ?? []).map(x => ({ ...x, name: name(x.value) }))
  const SIZES = words('Small', 'Medium', 'Large', 'Very large')
  /** Everything there is to choose, in the parts it is shown in. The search goes through the same list. */
  const parts = $derived<{ name: string; has: Control[] }[]>([
    { name: 'Who', has: [{ key: 'who', name: 'Who', as: 'gender sex', who: true }] },
    { name: 'Tags', has: [{ key: 'tags', name: 'Tags', picks: (facets?.tags ?? []).map(t => ({ value: String(t.id), name: t.name, count: t.count })) }] },
    { name: 'Their scenes', has: [{ key: 'scenes', name: 'How many scenes', as: 'number of', range: [0, 99999] }] },
    { name: 'About them', has: [
      { key: 'age', name: 'Age', as: 'years old born birthday', range: [18, 99] }, { key: 'alive', name: 'Living', as: 'dead', three: ['Alive', 'Died'] },
      { key: 'country', name: 'Country', as: 'nationality from', picks: counted(facets?.country, country) }, { key: 'ethnicity', name: 'Ethnicity', picks: counted(facets?.ethnicity) },
      { key: 'active', name: 'Active in', as: 'career year', range: [1950, 2100] }] },
    { name: 'Looks', has: [
      { key: 'height_cm', name: 'Height, cm', as: 'tall short', range: [120, 220] }, { key: 'build', name: 'Height group', picks: words('Tiny', 'Short', 'Average', 'Tall') }, { key: 'weight_kg', name: 'Weight, kg', range: [30, 200] },
      { key: 'hair', name: 'Hair', as: 'colour color', picks: counted(facets?.hair) }, { key: 'eyes', name: 'Eyes', as: 'colour color', picks: counted(facets?.eyes) },
      { key: 'tattoos', name: 'Tattoos', three: ['Some', 'None'] }, { key: 'piercings', name: 'Piercings', three: ['Some', 'None'] }] },
    { name: 'Body', has: [
      { key: 'bust', name: 'Bust, inches', as: 'measurements', range: [26, 50] }, { key: 'cup', name: 'Cup', as: 'bra breast size', cups: true }, { key: 'waist', name: 'Waist, inches', as: 'measurements', range: [18, 50] }, { key: 'hips', name: 'Hips, inches', as: 'measurements', range: [20, 60] },
      { key: 'breast_type', name: 'Breasts', as: 'breast type', picks: words('Natural', 'Fake') }, { key: 'breasts', name: 'Breast size', picks: SIZES }, { key: 'butt', name: 'Butt', picks: SIZES },
      { key: 'shape', name: 'Shape', as: 'figure', picks: words('Hourglass', 'Bottom hourglass', 'Top hourglass', 'Spoon', 'Triangle', 'Inverted triangle', 'Rectangle') }] },
    { name: 'Favourites and rating', has: [{ key: 'loved', name: 'Favourites', as: 'favorites heart', loved: true }, { key: 'rating', name: 'My rating, out of 10', as: 'stars score', range: [0, 10, 10] }, { key: 'sparks', name: 'Sparks I gave', as: 'liked appreciation count', range: [0, 99999] }] },
    { name: 'Pictures', has: [{ key: 'photo_size', name: 'Photo size', as: 'picture image small longest side pixels', range: [1, 20000] }] },
    { name: 'Details missing', has: [{ key: 'missing', name: 'Details missing', picks: LACKS.map(([value, name]) => ({ value, name })) }, { key: 'photo', name: 'Photo', as: 'picture image', three: ['Has one', 'Has none'] }, { key: 'linked', name: 'At a database', as: 'stashdb link', three: ['Linked', 'Not linked'] }] },
  ])
  const n = (keys: string[]) => peopleParts().filter(p => keys.includes(p.key.split(':')[0])).length
  let typed = $state(''), hits = $state(0)
  const text = $derived(typed.trim().toLowerCase()), said = (...l: (string | undefined)[]) => l.some(x => x?.toLowerCase().includes(text))
  /** What fits what was typed: a filter by its name or its part's, else only the choices in it that fit. */
  const found = $derived(!text ? [] : parts.flatMap(p => p.has.flatMap((c): Control[] => {
    if (said(p.name, c.name, c.as)) return 'picks' in c && !c.picks.length ? [] : [c]
    if ('who' in c) return GENDERS.some(([, t]) => said(t)) ? [c] : []
    if ('three' in c) return said(...c.three) && !['some', 'none'].includes(text) ? [c] : []
    const some = 'picks' in c ? c.picks.filter(x => said(x.name)) : []
    return some.length ? [{ ...c, picks: some } as Control] : []
  })))
  /** Enter goes to the first result, and presses it only if it was asked for by its name. */
  function first() {
    const to = document.querySelector<HTMLElement>('#side .finds :is(input, select, button)'); if (!to) return
    const row = to.closest('li') && to.querySelector('.what')?.textContent
    if (row ? row.toLowerCase().includes(text) && to.getAttribute('aria-pressed') === 'false' : to.closest('.pchips') && to.getAttribute('aria-pressed') === 'false' && to.dataset.name?.toLowerCase().includes(text)) to.click(); else to.focus()
  }
  // To change something the list of parts is needed, not what was searched for.
  $effect(() => { if (app.editing) typed = ''; if (app.editing.startsWith('custom:')) fold('Custom fields', true) })
  const chosen = (k: string, v: string) => (k === 'tags' ? (people.f.tags ?? []).includes(+v) : on(k as Lists, v))
</script>
{#snippet control(c: Control, titled = true)}
  <section>{#if titled && !('loved' in c)}<h4>{c.name}</h4>{/if}
    {#if 'range' in c}{@const k = c.key as Ranges}{@const [min, max, times] = c.range}
      {#if k === 'photo_size'}
        <p class="hint2">Longest side of the original photo, in pixels.</p>
        <div class="pchips" role="group" aria-label="Photo size choices">
          {#each [[699, 'Smaller than 700 px'], [480, 'At most 480 px']] as const as [to, name] (to)}
            {@const on = people.f.photo_size?.to === to && people.f.photo_size?.from == null}
            <button aria-pressed={on} onclick={() => photoSize(on ? undefined : { to })}>{name}</button>
          {/each}
          <button data-edit="photo_size_unknown" aria-pressed={people.f.photo_size_unknown === true} onclick={() => photoSize(undefined, people.f.photo_size_unknown ? undefined : 'unknown')}>Unknown size</button>
          <button aria-pressed={people.f.photo === false} onclick={() => photoSize(undefined, people.f.photo === false ? undefined : 'missing')}>No photo</button>
        </div>
      {/if}
      <div class="two" data-edit={k}>{#each [['from', k === 'photo_size' ? 'At least' : 'From'], ['to', k === 'photo_size' ? 'At most' : 'To']] as const as [end, l] (end)}<input type="number" {min} {max} step="1" inputmode="numeric" placeholder={l} aria-label="{c.name} {l.toLowerCase()}" value={value(k, end, times)} oninput={e => typing(k, end, e.currentTarget.value, times)} onchange={e => put(k, end, e.currentTarget.value, times)} />{/each}</div>
    {:else if 'cups' in c}
      <div class="two" data-edit="cup">{#each [['from', 'From'], ['to', 'To']] as const as [end, l] (end)}<select aria-label="Cup {l.toLowerCase()}" value={value('cup', end)} onchange={e => put('cup', end, e.currentTarget.value)}><option value="">{l}</option>{#each CUPS as c, n (c)}<option value={String(n)}>{c}</option>{/each}</select>{/each}</div>
    {:else if 'picks' in c}
      <div class="pchips" role="group" aria-label={c.name} data-edit={c.key}>{#each all[c.key] ? c.picks : c.picks.filter((x, i) => i < 12 || chosen(c.key, x.value)) as x (x.value)}<button data-edit="{c.key}:{x.value}" data-name={x.name} aria-pressed={chosen(c.key, x.value)} onclick={() => (c.key === 'tags' ? tag(+x.value) : flip(c.key as Lists, x.value))}>{x.name}{#if x.count != null}<i>{num(x.count)}</i>{/if}</button>{/each}{#if c.picks.length > 12 && !all[c.key]}<button class="every" onclick={() => (all[c.key] = true)}>All {num(c.picks.length)}</button>{/if}</div>
    {:else if 'three' in c}{@const k = c.key as Yes}
      <div class="seg" role="group" aria-label={c.name} data-edit={k}>{#each [[undefined, 'Any'], [true, c.three[0]], [false, c.three[1]]] as const as [v, t] (t)}<button aria-pressed={people.f[k] === v} onclick={() => yes(k, v)}>{t}</button>{/each}</div>
    {:else if 'loved' in c}
      <label class="tick" data-edit="loved"><input type="checkbox" checked={people.loved} onchange={e => { people.loved = e.currentTarget.checked; keep() }} />Favourites</label>
    {:else}
      <div class="whos" data-edit="who">{#each GENDERS as [g, t] (g)}<label class="tick"><input type="checkbox" checked={shown.includes(g)} onchange={e => who(g, e.currentTarget.checked)} />{t}</label>{/each}</div>
      <p class="hint2">{hidden().length ? 'Starts from your setting, which hides some.' : 'Those whose gender isn’t known are always shown.'} <a href="#/settings/taste/genders" onclick={() => (app.panel = false)}>Change the setting</a></p>
    {/if}
  </section>
{/snippet}
<div class="top">
  <div class="bar"><h2>Filter <span class="n">{total == null ? '' : num(total)}</span></h2>
    {#if peopleParts().length}<button onclick={e => { const it = e.currentTarget; clearPeople(); onwards(it) }}>Clear</button>{/if}
    <button class="x" aria-label="Close" onclick={() => (app.panel = false)}><Icon name="close" /></button></div>
  {#if peopleParts().length}<div class="picked"><div class="set"><div class="chips"><Chips parts={peopleParts()} /></div></div></div>{/if}
</div>
<SavedFilters page="performers" />
<input class="ffind" type="search" placeholder="Find a filter: age, a studio…" aria-label="Find a filter" bind:value={typed}
  onkeydown={e => { if (e.key === 'Escape' && typed) { e.preventDefault(); typed = '' } else if (e.key === 'Enter') { e.preventDefault(); first() } }} />
{#if text}
  <div class="finds">{#each found as c (c.key)}{@render control(c)}{/each}<TheirScenes set={people.scene} changed={keep} lists={['studio', 'tags']} {text} bind:hits />{#if (named || has('custom')) && said('Custom fields')}<section><h4>Custom fields</h4><Condition at={own} /></section>{/if}{#if !found.length && !hits && !((named || has('custom')) && said('Custom fields'))}<p class="hint2" role="status">No filter, name or choice fits that</p>{/if}</div>
{:else}
  {#each parts as p (p.name)}{@const has = p.has.filter(c => !('picks' in c) || c.picks.length)}{#if p.name === 'Their scenes'}<TheirScenes set={people.scene} changed={keep} lists={['studio', 'tags']} also={n(['scenes'])}>{#each has as c (c.key)}{@render control(c)}{/each}</TheirScenes>{:else if has.length}<section><Fold name={p.name} n={n(p.has.map(c => c.key))}>{#each has as c (c.key)}{@render control(c, c.name !== p.name)}{/each}</Fold></section>{/if}{/each}
  {#if named || has('custom')}<section><Fold name="Custom fields" n={people.f.custom?.length ?? 0}><Condition at={own} opens={() => fold('Custom fields', true)} /></Fold></section>{/if}
{/if}
