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
  import Chips, { onwards } from './Chips.svelte'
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
  // Custom fields are asked about the way scenes are, when anyone has some.
  let named = $state(false)
  $effect(() => { void app.revision; owned('performer').then(l => (named = l.length > 0)).catch(() => {}) })
  const own: Place = {
    load: () => owned('performer'), key: 'custom:', list: () => people.f.custom ?? [], put: l => { people.f = { ...people.f, custom: l }; keep() },
    count: l => api.post<Schemas['People']>('/performers/query', { ...body(), custom: tests(l), limit: 0 }).then(r => r.total),
  }
  type Ranges = 'age' | 'height_cm' | 'weight_kg' | 'bust' | 'cup' | 'waist' | 'hips' | 'scenes' | 'rating' | 'active'
  type Lists = 'breast_type' | 'breasts' | 'butt' | 'shape' | 'build' | 'hair' | 'eyes' | 'ethnicity' | 'country' | 'missing'
  type Yes = 'tattoos' | 'piercings' | 'alive' | 'linked' | 'photo'
  let pause: ReturnType<typeof setTimeout>
  const typing = (k: Ranges, end: 'from' | 'to', v: string, times = 1) => { clearTimeout(pause); pause = setTimeout(() => put(k, end, v, times), 450) }
  function put(k: Ranges, end: 'from' | 'to', v: string, times = 1) {
    clearTimeout(pause)
    const r: Range = { ...(people.f[k] ?? {}) }
    if (v.trim() === '' || !Number.isFinite(+v)) delete r[end]; else r[end] = +v * times
    people.f = { ...people.f, [k]: r }; keep()
  }
  function flip(k: Lists, v: string) {
    const now = people.f[k] ?? [], next = now.some(x => x.toLowerCase() === v.toLowerCase()) ? now.filter(x => x.toLowerCase() !== v.toLowerCase()) : [...now, v]
    people.f = { ...people.f, [k]: next }; keep()
  }
  function tag(id: number) { const now = people.f.tags ?? []; people.f = { ...people.f, tags: now.includes(id) ? now.filter(x => x !== id) : [...now, id] }; keep() }
  function yes(k: Yes, v: boolean | undefined) { const f: Details = { ...people.f }; if (v === undefined) delete f[k]; else f[k] = v; people.f = f; keep() }
  const value = (k: Ranges, end: 'from' | 'to', times = 1) => { const v = people.f[k]?.[end]; return v == null ? '' : String(v / times) }
  const on = (k: Lists, v: string) => (people.f[k] ?? []).some(x => x.toLowerCase() === v.toLowerCase())
</script>
{#snippet range(k: Ranges, name: string, min: number, max: number, times = 1)}
  <section><h4>{name}</h4><div class="two" data-edit={k}>{#each [['from', 'From'], ['to', 'To']] as const as [end, l] (end)}<input type="number" {min} {max} step="1" inputmode="numeric" placeholder={l} aria-label="{name} {l.toLowerCase()}" value={value(k, end, times)} oninput={e => typing(k, end, e.currentTarget.value, times)} onchange={e => put(k, end, e.currentTarget.value, times)} />{/each}</div></section>
{/snippet}
{#snippet picks(k: Lists, name: string, items: { value: string; count?: number }[], label = (v: string) => v)}
  {#if items.length}<section><h4>{name}</h4><div class="pchips" role="group" aria-label={name}>{#each all[k] ? items : items.slice(0, 12) as x (x.value)}<button aria-pressed={on(k, x.value)} onclick={() => flip(k, x.value)}>{label(x.value)}{#if x.count != null}<i>{num(x.count)}</i>{/if}</button>{/each}{#if items.length > 12 && !all[k]}<button class="every" onclick={() => (all[k] = true)}>All {items.length}</button>{/if}</div></section>{/if}
{/snippet}
{#snippet three(k: Yes, name: string, yesText: string, noText: string)}
  <section><h4>{name}</h4><div class="seg" role="group" aria-label={name}>{#each [[undefined, 'Any'], [true, yesText], [false, noText]] as const as [v, t] (t)}<button aria-pressed={people.f[k] === v} onclick={() => yes(k, v)}>{t}</button>{/each}</div></section>
{/snippet}
<div class="top">
  <div class="bar"><h2>Filter <span class="n">{total == null ? '' : num(total)}</span></h2>
    {#if peopleParts().length}<button onclick={e => { const it = e.currentTarget; clearPeople(); onwards(it) }}>Clear</button>{/if}
    <button class="x" aria-label="Close" onclick={() => (app.panel = false)}><Icon name="close" /></button></div>
  {#if peopleParts().length}<div class="picked"><div class="set"><div class="chips"><Chips parts={peopleParts()} /></div></div></div>{/if}
</div>
<SavedFilters page="performers" />
<section><label class="tick"><input type="checkbox" checked={people.loved} onchange={e => { people.loved = e.currentTarget.checked; keep() }} />Only favourites</label></section>
<section><h4>Who</h4><div class="whos">{#each GENDERS as [g, t] (g)}<label class="tick"><input type="checkbox" checked={shown.includes(g)} onchange={e => who(g, e.currentTarget.checked)} />{t}</label>{/each}</div>
  <p class="hint2">{hidden().length ? 'Starts from your setting, which hides some.' : 'Those whose gender isn’t known are always shown.'} <a href="#/settings/people" onclick={() => (app.panel = false)}>Change the setting</a></p></section>
<details class="whobox" open={has('age', 'alive', 'country', 'ethnicity', 'active') || undefined}><summary>About them</summary>
  {@render range('age', 'Age', 18, 99)}
  {@render three('alive', 'Living', 'Alive', 'Died')}
  {@render picks('country', 'Country', facets?.country ?? [], country)}
  {@render picks('ethnicity', 'Ethnicity', facets?.ethnicity ?? [])}
  {@render range('active', 'Active in', 1950, 2100)}
</details>
<details class="whobox" open={has('height_cm', 'weight_kg', 'build', 'hair', 'eyes') || undefined}><summary>Looks</summary>
  {@render range('height_cm', 'Height, cm', 120, 220)}
  {@render picks('build', 'Height group', ['Tiny', 'Short', 'Average', 'Tall'].map(value => ({ value })))}
  {@render range('weight_kg', 'Weight, kg', 30, 200)}
  {@render picks('hair', 'Hair', facets?.hair ?? [])}
  {@render picks('eyes', 'Eyes', facets?.eyes ?? [])}
</details>
<details class="whobox" open={has('bust', 'cup', 'waist', 'hips', 'breast_type', 'breasts', 'butt', 'shape') || undefined}><summary>Body</summary>
  {@render range('bust', 'Bust, inches', 26, 50)}
  <section><h4>Cup</h4><div class="two" data-edit="cup">{#each [['from', 'From'], ['to', 'To']] as const as [end, l] (end)}<select aria-label="Cup {l.toLowerCase()}" value={value('cup', end)} onchange={e => put('cup', end, e.currentTarget.value)}><option value="">{l}</option>{#each CUPS as c, n (c)}<option value={String(n)}>{c}</option>{/each}</select>{/each}</div></section>
  {@render range('waist', 'Waist, inches', 18, 50)}
  {@render range('hips', 'Hips, inches', 20, 60)}
  {@render picks('breast_type', 'Breasts', ['Natural', 'Fake'].map(value => ({ value })))}
  {@render picks('breasts', 'Breast size', ['Small', 'Medium', 'Large', 'Very large'].map(value => ({ value })))}
  {@render picks('butt', 'Butt', ['Small', 'Medium', 'Large', 'Very large'].map(value => ({ value })))}
  {@render picks('shape', 'Shape', ['Hourglass', 'Bottom hourglass', 'Top hourglass', 'Spoon', 'Triangle', 'Inverted triangle', 'Rectangle'].map(value => ({ value })))}
</details>
<details class="whobox" open={has('tattoos', 'piercings', 'tags', 'scenes', 'rating', 'linked', 'photo') || undefined}><summary>More</summary>
  {@render three('tattoos', 'Tattoos', 'Some', 'None')}
  {@render three('piercings', 'Piercings', 'Some', 'None')}
  {#if facets?.tags.length}<section><h4>Tags</h4><div class="pchips" role="group" aria-label="Tags">{#each all.tags ? facets.tags : facets.tags.slice(0, 12) as t (t.id)}<button aria-pressed={(people.f.tags ?? []).includes(t.id)} onclick={() => tag(t.id)}>{t.name}<i>{num(t.count)}</i></button>{/each}{#if facets.tags.length > 12 && !all.tags}<button class="every" onclick={() => (all.tags = true)}>All {facets.tags.length}</button>{/if}</div></section>{/if}
  {@render range('scenes', 'Scenes', 0, 99999)}
  {@render range('rating', 'My rating, out of 10', 0, 10, 10)}
  {@render three('linked', 'At a database', 'Linked', 'Not linked')}
  {@render three('photo', 'Photo', 'Has one', 'Has none')}
</details>
{#if named || has('custom')}<section><h4>Custom fields</h4><Condition at={own} /></section>{/if}
{@render picks('missing', 'Details missing', LACKS.map(([value]) => ({ value })), v => LACKS.find(([l]) => l === v)![1])}
