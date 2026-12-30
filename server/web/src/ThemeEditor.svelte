<script lang="ts">
  import { COLOURS, FONTS, HEADINGS, parse, write, type Colour, type Custom } from './lib/custom'
  import ColourPick from './ColourPick.svelte'
  import { baseOf, build, put } from './lib/page-theme'
  import { device } from './lib/state.svelte'
  import AdjustBackdrop from './AdjustBackdrop.svelte'
  import { BACKDROPS, CARDS, THEMES, backdrop } from './lib/themes'
  import { slim } from './lib/tune'
  import { shareAt } from './lib/own'
  import { onDestroy } from 'svelte'

  /** The colours worth a picker; the rest follow the theme it is based on, and a file can still set them. */
  const PICK: [Colour, string][] = [['bg', 'Background'], ['bg2', 'Cards'], ['ink', 'Text'], ['dim', 'Quiet text'], ['accent', 'Main'], ['on', 'Text on main'], ['accent2', 'Second'], ['accent3', 'Third']]
  const MORE = (Object.entries(COLOURS) as [Colour, string][]).filter(([k]) => !PICK.some(([p]) => p === k))
  let picking = $state<Colour | null>('accent'), more = $state(false)
  const root = document.documentElement
  let draft = $state<Custom | null>(null), text = $state(''), asText = $state(false), problems = $state<string[]>([]), warnings = $state<string[]>([]), skipped = $state<string[]>([])
  /** The kept theme being changed; none while making a new one. */
  let changing: string | null = null
  const used = $derived(device.theme === 'custom' ? device.own.find(x => x.id === device.customId) : undefined)
  const mode = $derived(device.dark ? 'dark' : 'light')
  const base = $derived(draft ? baseOf(draft.base).palette[mode] : null)

  function open(from: Custom | null, id: string | null = null) {
    changing = id
    draft = from ? structuredClone($state.snapshot(from)) : { name: 'My theme', base: device.theme === 'custom' ? used?.theme.base ?? 'alcova' : device.theme, dark: {}, light: {}, shape: {} }
    text = write(draft); asText = false
  }
  const behind = (t: Custom) => backdrop('theme', t.base, t.shape.backdrop)
  /** While editing, the page wears the draft, under a name of its own so the kept theme is untouched. */
  $effect(() => {
    if (!draft) return
    const r = asText ? parse(text) : { ok: true as const, theme: draft, skipped: [] }
    if (!r.ok) { problems = r.problems; warnings = []; skipped = []; return }
    const b = build(r.theme, 'custom-draft')
    problems = []; warnings = b.warnings; skipped = r.skipped; put('custom-draft', b.css); root.dataset.theme = 'custom-draft'
    device.try({ behind: behind(r.theme), tune: $state.snapshot(r.theme.tune) ?? {} })
  })
  function close() { draft = null; problems = []; warnings = []; skipped = []; put('custom-draft', null); root.dataset.theme = device.theme; device.try(null) }
  onDestroy(close)
  function keep() {
    const got = device.keep(asText ? text : write(draft!), changing)
    if (got.length) problems = got; else close()
  }
  function toText(on: boolean) {
    if (on) text = write(draft!)
    else { const r = parse(text); if (!r.ok) { problems = r.problems; return } draft = r.theme }
    asText = on
  }
  function setColour(k: Colour, x: string) { if (draft && /^#[0-9a-f]{3,8}$/i.test(x)) draft[mode] = { ...draft[mode], [k]: x.toLowerCase() } }
  const now = (k: Colour) => draft?.[mode][k] ?? base?.[k] ?? '#000000'
  function download() {
    const a = document.createElement('a'), name = (used?.theme.name ?? 'theme').toLowerCase().replace(/[^a-z0-9]+/g, '-')
    a.href = URL.createObjectURL(new Blob([used?.text ?? ''], { type: 'application/toml' })); a.download = `${name}.alcova-theme.toml`; a.click()
    setTimeout(() => URL.revokeObjectURL(a.href), 1000)
  }
  async function load(e: Event & { currentTarget: HTMLInputElement }) {
    const f = e.currentTarget.files?.[0]; e.currentTarget.value = ''
    if (!f) return
    if (f.size > 20_000) { problems = ['The file is too long for a theme']; return }
    const t = await f.text(), r = parse(t)
    if (!draft) open(r.ok ? r.theme : null)
    text = t; asText = true
  }
</script>

<h4 class="tgroup">Your own</h4>
<div class="themes" id="s-own-theme">
  {#each device.own as o (o.id)}<button class="theme1" data-theme="own-{o.id}" data-mode={mode} aria-pressed={used?.id === o.id} onclick={() => device.wear(o.id)}><span class="dots" aria-hidden="true"><i></i><i></i><i></i></span><b>{o.theme.name}</b><small>{o.theme.by ? `By ${o.theme.by}` : 'On this device'}</small></button>{/each}
  {#if !draft}<div class="tmine">
    {#if used}<button class="do" onclick={() => open(used.from ? { ...used.theme, by: undefined } : used.theme, used.id)}>Change</button>{/if}
    <button class="do" onclick={() => open(null)}>Make your own</button>
    <a class="do" href="#/settings/look/themes">More themes</a>
    <label class="do">Open a file<input type="file" accept=".toml,text/plain" hidden onchange={load} /></label>
    {#if used}{#if !used.from}<a class="do" href={shareAt(used.theme.name, used.text)} target="_blank" rel="noreferrer noopener" title="Opens a form on GitHub with this theme filled in">Share</a>{/if}<button class="do" onclick={download}>Download</button><button class="do danger" onclick={() => device.forget(used.id)}>Remove</button>{/if}
  </div>{/if}
</div>
{#if draft}<div class="tedit" role="group" aria-label="Your own theme">
  <p class="mock">The page shows it as you go. Nothing is kept until you save.</p>
  {#if asText}<label class="fld tfile"><textarea aria-label="Theme file" bind:value={text} rows="14" spellcheck="false"></textarea></label>
  {:else}
    <div class="trow"><label class="fld"><span>Name</span><input bind:value={draft.name} maxlength="40" /></label>
      <label class="fld"><span>Starts from</span><select bind:value={draft.base} onchange={() => { if (!draft!.shape.backdrop) draft!.tune = undefined }}>{#each THEMES as t (t.id)}<option value={t.id}>{t.name}</option>{/each}</select></label></div>
    <p class="mock">Colours for {mode}. Switch Colours above to change the other.</p>
    <div class="tcols">{#each more ? [...PICK, ...MORE] : PICK as [k, label] (k)}<div class="tcol" class:on={picking === k}><button class="sw" style:--c={now(k)} aria-label="Change {label.toLowerCase()}" aria-pressed={picking === k} onclick={() => (picking = k)}></button><span>{label}</span></div>{/each}<button class="do tmore" onclick={() => (more = !more)}>{more ? 'Fewer colours' : 'More colours'}</button></div>
    {#if picking}{@const k = picking}{@const label = [...PICK, ...MORE].find(([c]) => c === k)?.[1] ?? k}<ColourPick value={now(k)} {label} set={x => setColour(k, x)} />{/if}
    <div class="trow">
      <label class="fld"><span>Corners</span><input type="range" min="6" max="20" value={draft.shape.corners ?? 12} oninput={e => (draft!.shape.corners = +e.currentTarget.value)} /></label>
      <label class="fld"><span>Headings</span><select bind:value={draft.shape.headings}><option value={undefined}>As the theme</option>{#each Object.keys(HEADINGS) as h (h)}<option>{h}</option>{/each}</select></label>
      <label class="fld"><span>Font</span><select bind:value={draft.shape.font}><option value={undefined}>As the theme</option>{#each Object.keys(FONTS) as f (f)}<option>{f}</option>{/each}</select></label>
      <label class="fld"><span>Card layout</span><select bind:value={draft.shape.cards}><option value={undefined}>As {THEMES.find(t => t.id === draft!.base)?.name}</option>{#each CARDS.filter(c => c.id !== 'theme') as c (c.id)}<option value={c.id}>{c.name}</option>{/each}</select></label>
      <label class="fld"><span>Backdrop</span><select bind:value={draft.shape.backdrop} onchange={() => (draft!.tune = undefined)}><option value={undefined}>As {THEMES.find(t => t.id === draft!.base)?.name}</option>{#each BACKDROPS.filter(b => b.id !== 'theme') as b (b.id)}<option value={b.id}>{b.name}</option>{/each}</select></label>
    </div>
    <AdjustBackdrop kind={behind(draft)} tune={draft.tune ?? {}} set={t => (draft!.tune = slim(behind(draft!), t))} />
  {/if}
  {#if problems.length}<ul class="tproblems" role="alert">{#each problems as p (p)}<li>{p}</li>{/each}</ul>
  {:else if warnings.length}<div class="twarn" role="status"><b>Hard to read</b><ul>{#each warnings as p (p)}<li>{p}</li>{/each}</ul></div>{/if}
  {#if skipped.length}<div class="twarn" role="status"><b>Left out</b><p>This version of Alcova doesn't know {skipped.join(', ')}. The rest works.</p></div>{/if}
  <div class="tmine"><button class="do" onclick={() => toText(!asText)}>{asText ? 'Back to the pickers' : 'Edit as a file'}</button><span></span><button class="do" onclick={close}>Cancel</button><button class="do main" disabled={problems.length > 0} onclick={keep}>Save and use</button></div>
</div>{/if}
