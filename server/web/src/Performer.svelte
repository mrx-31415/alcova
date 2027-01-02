<script lang="ts">
  import FindDetails from './FindDetails.svelte'
  import { personMatches } from './lib/find-details'
  import Custom from './Custom.svelte'
  import Wash from './Wash.svelte'
  import { ask, known, scenesOf } from './lib/pages'
  import PerformerEditor from './PerformerEditor.svelte'
  import Rating from './Rating.svelte'
  import { api, type Schemas } from './lib/api'
  import { keep } from './lib/saving.svelte'
  import { day, num } from './lib/format'
  import { app, device } from './lib/state.svelte'
  import { steady } from './lib/steady'
  import Icon from './Icon.svelte'
  import Photo from './Photo.svelte'
  import Compare from './Compare.svelte'
  import Improve from './Improve.svelte'
  import { bothOf, type Pair } from './lib/better'
  import SceneCard from './SceneCard.svelte'
  import SparkPlaces from './SparkPlaces.svelte'
  import Sparks from './Sparks.svelte'
  import TableHead from './TableHead.svelte'
  /** One performer: who they are, and their scenes. */
  let { id }: { id: number } = $props()
  let finding = $state(false), editing = $state(false), saved = $state<number[]>([])
  const edited = (runs: number[], now: Schemas['Performer']) => { editing = false; if (p?.id === now.id) p = { ...now, my: p.my }; saved = runs }
  async function unsave() { for (const r of [...saved].reverse()) await api.post(`/runs/${r}/undo`, {}); saved = []; p = await api.get<Schemas['Performer']>('/performers/' + id) }
  let p = $state<Schemas['Performer'] | null>(null), scenes = $state<Schemas['Card'][]>([]), total = $state(0), wrong = $state(''), end = $state<HTMLElement>(), busy = false
  // A small photo can be made sharper, where a plugin does that. One that was just made wipes in, in the photo's own place.
  let better = $state<Schemas['BetterOne'] | null>(null), pair = $state<Pair | null>(null)
  const makes = $derived(!!app.me?.can_edit && !!app.me.made_by.some(m => m.kind === 'better-picture'))
  const picture = $derived(p?.picture)
  $effect(() => { better = null; if (!makes || !picture) return; let off = false; api.get<Schemas['BetterOne']>(`/better-pictures/performer/${id}`).then(r => { if (!off) better = r }, () => {}); return () => { off = true } })
  const land = new Intl.DisplayNames(['en'], { type: 'region' })
  const country = (c: string) => { try { return /^[A-Z]{2}$/.test(c) ? land.of(c) ?? c : c } catch { return c } }
  const query = () => ({ filter: { field: 'performers', op: 'any', value: [id] }, sort: 'date', desc: true })
  $effect(() => {
    const me = id, was = known<Schemas['Performer']>('/performers/' + me), had = known<Schemas['Page']>('/scenes/query', scenesOf('performers', me))
    // Seen a moment ago: shown at once, and asked again.
    if (was) p = was
    if (had) { scenes = had.items; total = had.total }
    ask<Schemas['Performer']>('/performers/' + me).then(r => { if (me === id) { p = r; wrong = '' } }).catch(e => (wrong = (e as Error).message))
    ask<Schemas['Page']>('/scenes/query', scenesOf('performers', me)).then(r => { if (me === id) { scenes = r.items; total = r.total } }).catch(() => {})
  })
  async function more() {
    if (busy || scenes.length >= total) return
    busy = true
    try { const r = await api.post<Schemas['Page']>('/scenes/query', { ...query(), offset: scenes.length, limit: 60 }); scenes = [...scenes, ...r.items] } finally { busy = false }
  }
  $effect(() => {
    if (!end) return
    const o = new IntersectionObserver(e => { if (e[0].isIntersecting) more() }, { rootMargin: '1200px' })
    o.observe(end); return () => o.disconnect()
  })
  const again = async () => { p = await api.get<Schemas['Performer']>('/performers/' + id) }
  function rate(r: number | null) {
    if (!p) return
    const it = p, was = it.my.rating, at = `/me/ratings/performer/${it.id}`
    it.my.rating = r
    keep({ key: at, name: 'Your rating', was, now: r, send: v => (v ? api.put(at, { rating: v }) : api.delete(at)), back: v => (it.my.rating = v) })
  }
  function like() {
    if (!p) return
    const it = p, was = it.my.favorite, at = `/me/favorites/performer/${it.id}`
    it.my.favorite = !was
    keep({ key: at, name: 'Your favourite', was, now: !was, send: v => (v ? api.put(at, {}) : api.delete(at)), back: v => (it.my.favorite = v) })
  }
  /** Natural or Fake, as the databases say it; they also say NA for men. */
  const kind = (t: string | null | undefined) => (t && t.toUpperCase() !== 'NA' ? t[0].toUpperCase() + t.slice(1).toLowerCase() : null)
  const year = (d: string | null | undefined) => d?.slice(0, 4)
  const host = (u: string) => { try { return new URL(u).host } catch { return null } }
  // One link a site, named by the site; the databases' pages first.
  const links = $derived(p ? [...new Map([...p.services.filter(s => s.page).map(s => [s.name, s.page!] as const), ...p.links.filter(u => /^https?:/.test(u) && host(u)).map(u => [host(u)!.replace(/^www\./, ''), u] as const)]).entries()] : [])
  const sizes = $derived(p ? ([[p.bust ? `${p.bust}${p.cup ?? ''}` : null, 'Bust'], [p.waist, 'Waist'], [p.hips, 'Hips'], [kind(p.breast_type), 'Breasts']] as [string | number | null, string][]).filter(x => x[0]) : [])
  type Row = [string, string | number | null | undefined | false]
  const facts = (rows: Row[]) => rows.filter((r): r is [string, string] => !!r[1])
  const about = $derived(p ? facts([['Born', p.birthdate && day(p.birthdate)], ['Died', p.death_date && day(p.death_date)], ['Country', p.country && country(p.country)], ['Ethnicity', p.ethnicity], ['Active', year(p.career_start) && `${year(p.career_start)} to ${year(p.career_end) ?? 'now'}`]]) : [])
  const looks = $derived(p ? facts([['Hair', p.hair_color], ['Eyes', p.eye_color], ['Height', p.height_cm && [`${p.height_cm} cm`, p.body.height?.toLowerCase()].filter(Boolean).join(', ')], ['Weight', p.weight_kg && `${p.weight_kg} kg`], ['Shape', p.body.shape], ['Breasts', p.body.breasts], ['Breast type', kind(p.breast_type)], ['Butt', p.body.butt], ['Tattoos', p.tattoos], ['Piercings', p.piercings]]) : [])
  const aka = $derived(p ? p.aliases.slice(0, 5).join(', ') + (p.aliases.length > 5 ? ` and ${p.aliases.length - 5} more` : '') : '')
</script>
{#if wrong}<div class="head"><a class="back" href="#/performers"><Icon name="back" />Performers</a></div><p class="wrong" role="alert">{wrong}</p>
{:else if p}
  <Wash hash={p.picture} />
  <div class="hero">
    {#if makes}<div>{#if pair}{#key pair.after}<Compare fresh={pair.fresh && !pair.old} old={pair.old} before={pair.before} after={pair.after} alt={p.name} />{/key}{:else}<Photo name={p.name} hash={p.picture} clip={p.clip} sizes="(max-width:760px) 94vw, 380px" />{/if}
      <Improve bind:one={better} bind:pair id={p.id} place="page" changed={again} /></div>
    {:else}<Photo name={p.name} hash={p.picture} clip={p.clip} sizes="(max-width:760px) 94vw, 380px" />{/if}
    <div class="id">
      <button class="back" onclick={() => (history.length > 1 ? history.back() : (location.hash = '#/performers'))}><Icon name="back" />Back</button>
      <h1>{p.name}</h1>
      {#if p.disambiguation}<p class="aka">{p.disambiguation}</p>{/if}
      {#if aka}<p class="aka">Also {aka}</p>{/if}
      <p class="quick">{#if p.age != null}<b>{p.death_date ? `${p.age} at death` : `${p.age} years`}</b>{/if}{#if p.country}<span>{country(p.country)}</span>{/if}{#if p.height_cm}<span>{p.height_cm} cm</span>{/if}<span>{num(p.scenes)} {p.scenes === 1 ? 'scene' : 'scenes'}</span></p>
      {#if sizes.length}<div class="sizes">{#each sizes as [v, k] (k)}<div><b>{v}</b><span>{k}</span></div>{/each}</div>{/if}
      <div class="rrow"><div class="mine"><Rating value={p.my.rating} set={rate} /><button class="heart" aria-label="Favourite" aria-pressed={p.my.favorite} onclick={like}>{p.my.favorite ? '♥' : '♡'}</button></div>{#key p.id}<Sparks performer={p.id} bind:total={p.my.sparks} />{/key}{#if app.me?.can_edit}<button class="do edit1" onclick={() => (editing = true)}><Icon name="pen" /><span class="say">Edit</span></button><button class="do" onclick={() => (finding = true)}><Icon name="search" />Find details</button>{#if saved.length}<span class="strip" role="status"><span>Saved</span><button class="do" onclick={unsave}>Undo</button></span>{/if}{/if}</div>
      {#if about.length || looks.length}<div class="groups">
        {#each [['About', about], ['Looks', looks]] as const as [t, rows] (t)}{#if rows.length}<section class="facts"><h4>{t}</h4><dl>{#each rows as [k, v] (k)}<div><dt>{k}</dt><dd>{v}</dd></div>{/each}</dl></section>{/if}{/each}
      </div>{/if}
      {#if p.details}<p class="bio">{p.details}</p>{/if}
      {#if links.length}<p class="links">{#each links as [h, u] (h)}<a href={u} target="_blank" rel="noreferrer noopener">{#if p.link_icons}<img src="/api/v1/link-icon?host={encodeURIComponent(host(u)!)}" alt="" loading="lazy" fetchpriority="low" onerror={e => e.currentTarget.remove()} />{/if}{h}</a>{/each}</p>{/if}
    </div>
  </div>
  <Custom kind="performer" id={p.id} />
  {#if p.my.sparks}<SparkPlaces performer={p.id} />{/if}
  <div class="head"><h2>Scenes</h2><span class="n">{num(total)}</span><button class="do" onclick={() => app.only({ kind: 'performers', id: p!.id, name: p!.name })}>Filter scenes</button></div>
  <div class="grid" {@attach steady}>{#if device.cards === 'table'}<TableHead />{/if}{#each scenes as s (s.id)}<SceneCard scene={s} />{/each}</div>
  <div class="end" bind:this={end}></div>
{/if}
{#if finding && p}<FindDetails available={p.can_look_up} search={words => personMatches(p!.id, words)} close={() => (finding = false)}
  save={async b => { const e = await api.change<Schemas['PerformerEdited']>(`/performers/${p!.id}`, b); edited(e.run ? [e.run] : [], e.performer) }} />{/if}
{#if editing && p}<PerformerEditor {p} bind:better compare={() => { pair = bothOf(better); setTimeout(() => document.querySelector('.cmp')?.scrollIntoView({ block: 'nearest' }), 100) }} changed={again} close={() => (editing = false)} done={edited} />{/if}
