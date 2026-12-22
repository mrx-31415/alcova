<script lang="ts">
  /** Themes people shared. A tap keeps one on this device and wears it. */
  import { api, type Schemas } from './lib/api'
  import Icon from './Icon.svelte'
  import { signed } from './lib/own'
  import { check, put } from './lib/page-theme'
  import { device } from './lib/state.svelte'
  import { onDestroy } from 'svelte'
  type One = { id: string; name: string; by: string; hard: boolean; text: string; css: string }
  let all = $state.raw<One[] | null>(null), wrong = $state(''), words = $state(''), most = $state(60)
  async function read() {
    wrong = ''
    try {
      const list = await api.get<Schemas['SharedTheme'][]>('/shared-themes')
      // Checked here once more, with this version's own rules; a file that doesn't pass is not shown.
      all = list.flatMap(t => { const text = signed(t.file, t.by), r = check(text); return r.ok ? [{ id: t.id, name: r.theme.name, by: t.by, hard: r.warnings.length > 0, text, css: r.css.replaceAll('data-theme=custom', 'data-theme=shared-' + t.id) }] : [] })
    } catch (e) { wrong = (e as Error).message }
  }
  read()
  const found = $derived((all ?? []).filter(t => !words.trim() || `${t.name} ${t.by}`.toLowerCase().includes(words.trim().toLowerCase()))), shown = $derived(found.slice(0, most))
  $effect(() => put('shared-themes', shown.map(t => t.css).join('')))
  onDestroy(() => put('shared-themes', null))
  const got = (t: One) => device.own.find(o => o.from === t.id), worn = (t: One) => device.theme === 'custom' && got(t)?.id === device.customId
  function use(t: One) { const had = got(t); if (had && had.text === t.text) device.wear(had.id); else { const no = device.keep(t.text, had?.id, t.id); wrong = no.join('. ') } }
</script>
<div class="head"><a class="back" href="#/settings/look"><Icon name="back" />Look</a></div>
<h2 id="s-themes">More themes</h2>
<p class="mock">Made and shared by people who use Alcova. Tap one to use it on this device. The list comes from a public page on GitHub, which this server asks when you open this.</p>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{#if !all}<button class="do" onclick={read}>Try again</button>{/if}{/if}
{#if all}
  {#if all.length > 12}<label class="fld"><input type="search" aria-label="Find a theme" placeholder="Find a theme" bind:value={words} /></label>{/if}
  <div class="shares">{#each shown as t (t.id)}<button class="share1" data-theme="shared-{t.id}" data-mode={device.dark ? 'dark' : 'light'} aria-pressed={worn(t)} onclick={() => use(t)}><span class="mini" aria-hidden="true"><i></i><i></i></span><span class="what"><b>{t.name}</b><small>By {t.by}{t.hard ? ' · hard to read' : ''}</small>{#if worn(t)}<span class="is">In use</span>{/if}</span></button>{:else}<p class="mock">No theme is called that.</p>{/each}</div>
  {#if found.length > most}<button class="do" onclick={() => (most += 60)}>Show more</button>{/if}
{:else if !wrong}<p class="mock" role="status">Looking for themes…</p>{/if}
