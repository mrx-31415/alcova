<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { blank, LACKS, question, type Cond, type View } from './lib/filter'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  import { keep, look } from './lib/tags.svelte'
  import Icon from './Icon.svelte'
  /** Ready-made filters for what may need work, with how many each finds. Each opens the place to do it, with the filter set. */
  type Check = { id: string; title: string; about: string; fine: string; open: () => void; count: () => Promise<number> }
  const lack = (id: string): View => { const v = blank('created_at'); v.sets[0].chips = [{ ...LACKS.find(c => c.id === id)!, not: false }]; return v }
  const cond = (c: Cond): View => { const v = blank('created_at'); v.sets[0].conds = [c]; return v }
  const scenes = (v: View) => ({ count: async () => (await api.post<{ total: number }>('/scenes/query', { ...question(v), limit: 0 })).total, open: () => app.show(v) })
  let tagsOnce: Promise<Schemas['Tags']> | null = null
  const tags = () => (tagsOnce ??= api.get<Schemas['Tags']>('/tags'))
  const onTags = (only: string) => () => { look.q = ''; look.only = [only]; keep(); location.hash = '#/tags' }
  let waiting: Promise<Schemas['NewScenes']> | null = null
  const news = () => (waiting ??= api.get<Schemas['NewScenes']>('/new-scenes'))
  let twice: Promise<Schemas['Duplicates']> | null = null
  const copies = () => (twice ??= api.get<Schemas['Duplicates']>('/duplicates?kind=same&differ=8&limit=0'))
  const GROUPS: [string, Check[]][] = [
    ['Needs you', [
      { id: 'review', title: 'New scenes to review', about: 'More than one possible match, or none found.', fine: 'No new scenes wait for you', open: () => (location.hash = '#/new'), count: async () => (await news()).scenes.filter(s => s.state === 'choice' || s.state === 'nothing').length },
      { id: 'new', title: 'New scenes not looked up', about: 'Found by a scan, without details yet.', fine: 'Every new scene was looked up', open: () => (location.hash = '#/new'), count: async () => (await news()).scenes.filter(s => s.state === 'new').length },
    ]],
    ['Missing details', [
      { id: 'linked', title: 'Not linked to a database', about: 'Finding details can match these.', fine: 'Every scene is linked to a database', ...scenes(cond({ field: 'services', op: 'is_null', text: 'Not linked to a database' })) },
      { id: 'performers', title: 'No performers', about: 'Often filled in by finding details.', fine: 'Every scene has performers', ...scenes(lack('performers')) },
      { id: 'studio', title: 'No studio', about: 'These are missing from every studio page.', fine: 'Every scene has a studio', ...scenes(lack('studio')) },
      { id: 'date', title: 'No release date', about: 'Sorting by date puts these last.', fine: 'Every scene has a release date', ...scenes(lack('date')) },
      { id: 'tags', title: 'No tags', about: 'Tag filters never find these.', fine: 'Every scene has tags', ...scenes(lack('tags')) },
      { id: 'cover', title: 'No picture', about: 'Shown as an empty card.', fine: 'Every scene has a picture', ...scenes(cond({ field: 'cover', op: 'is_null', text: 'No picture' })) },
    ]],
    ['Performers', [
      { id: 'people', title: 'Performers there twice', about: 'Probably one person, with the scenes split in two.', fine: 'No performer is there twice', open: () => (location.hash = '#/health/duplicates/performers'), count: async () => (await api.get<Schemas['Doubles']>('/performers/doubles?limit=0')).total },
    ]],
    ['Tags', [
      { id: 'tidy', title: 'Tags that may need tidying', about: 'Look alike, are one tag at a database, or loop in the tree.', fine: 'No tags need tidying', open: () => (location.hash = '#/tags/tidy'), count: async () => (await api.get<Schemas['Tidy']>('/tags/tidy')).found.length },
      { id: 'once', title: 'Tags used once', about: 'Keep them, or merge them into others.', fine: 'No tag is used only once', open: onTags('once'), count: async () => (await tags()).tags.filter(t => t.scenes === 1).length },
      { id: 'unused', title: 'Tags not used', about: 'On no scene, moment or performer.', fine: 'Every tag is used', open: onTags('unused'), count: async () => (await tags()).tags.filter(t => t.total === 0 && t.moments === 0 && t.performers === 0).length },
    ]],
    ['Files', [
      { id: 'same', title: 'Files there more than once', about: 'Exactly the same file, in more than one place.', fine: 'No file is there twice', open: () => (location.hash = '#/health/duplicates/same'), count: async () => (await copies()).same },
      { id: 'alike', title: 'Videos that look alike', about: 'Often one video in two qualities, or a cut version.', fine: 'No videos look alike', open: () => (location.hash = '#/health/duplicates/alike'), count: async () => { const c = await copies(); return c.alike + c.other_length } },
      { id: 'unreadable', title: 'Files that can’t be read', about: 'Empty, cut off, damaged, or not a video.', fine: 'Every file can be read', open: () => (location.hash = '#/health/unreadable'), count: async () => (await api.get<Schemas['Unreadable']>('/files/unreadable')).total },
      { id: 'file', title: 'Files not found', about: 'Moved, or on a disk that is off. Nothing was removed.', fine: 'Every file is where it was', ...scenes(lack('file')) },
    ]],
  ]
  let n = $state<Record<string, number | null>>({}), wrong = $state('')
  $effect(() => untrack(() => { for (const [, l] of GROUPS) for (const c of l) c.count().then(x => (n[c.id] = x)).catch(e => { n[c.id] = null; wrong = (e as Error).message }) }))
  const ready = $derived(GROUPS.every(([, l]) => l.every(c => c.id in n)))
  const fine = $derived(GROUPS.flatMap(([, l]) => l.filter(c => n[c.id] === 0)))
</script>
<p class="mock hl-lead">Ready-made filters for what may need work. Each opens the list with the filter set, so you can narrow it down or save it.</p>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#each GROUPS as [name, l] (name)}{@const some = l.filter(c => n[c.id])}{#if some.length}
  <section class="npart" aria-label={name}><h2>{name}</h2>
    <div class="hl">{#each some as c (c.id)}<button class="hl-card" onclick={c.open}><b class="hl-n">{num(n[c.id]!)}</b><span><b>{c.title}</b><small>{c.about}</small></span><span class="hl-go"><Icon name="back" /></span></button>{/each}</div>
  </section>{/if}{/each}
{#if ready && fine.length}<p class="hl-fine" role="status"><Icon name="check" /><span>{fine.map(c => c.fine).join(' · ')}</span></p>{/if}
{#if ready && !GROUPS.some(([, l]) => l.some(c => n[c.id]))}<p class="mock">Nothing needs work.</p>{/if}
<style>
  .hl-lead { margin: 0 0 18px; max-width: 640px; }
  .hl { display: grid; grid-template-columns: repeat(auto-fill, minmax(300px, 1fr)); gap: 10px; }
  .hl-card { display: grid; grid-template-columns: 64px 1fr 20px; gap: 12px; align-items: center; padding: 14px 16px; border-radius: calc(16px * var(--rs)); background: var(--up); text-align: left; }
  .hl-card:hover, .hl-card:focus-visible { background: color-mix(in srgb, var(--accent) 14%, var(--up)); }
  .hl-n { font-size: 24px; font-variant-numeric: tabular-nums; text-align: right; }
  .hl-card span { display: grid; gap: 2px; min-width: 0; }
  .hl-card small { color: var(--dim); }
  .hl-go { display: flex; transform: rotate(180deg); color: var(--dim); }
  .hl-go :global(svg) { width: 18px; height: 18px; }
  .hl-fine { display: flex; gap: 10px; align-items: flex-start; margin-top: 18px; color: var(--dim); font-size: 14px; }
  .hl-fine :global(svg) { flex: none; width: 18px; height: 18px; margin-top: 1px; color: #8fdfb0; }
  @media (max-width: 760px) { .hl { grid-template-columns: 1fr; } }
</style>
