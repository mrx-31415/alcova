<script lang="ts">
  import { untrack } from 'svelte'
  import { api, type Schemas } from './lib/api'
  import { ago, bytes, num } from './lib/format'
  import { app } from './lib/state.svelte'
  import { REASONS, byReason, cantRead, placeOf } from './lib/unreadable'
  import Icon from './Icon.svelte'
  /** Files Alcova couldn't read, with what is wrong with each. */
  let got = $state<Schemas['Unreadable'] | null>(null), wrong = $state(''), busy = $state(false), asked = 0
  async function read() { const mine = ++asked; try { const r = await api.get<Schemas['Unreadable']>('/files/unreadable'); if (mine === asked) { got = r; wrong = '' } } catch (e) { if (mine === asked) wrong = (e as Error).message } }
  async function again(files?: number[]) { busy = true; wrong = ''; try { await api.post('/files/unreadable/retry', files ? { files } : {}); await read() } catch (e) { wrong = (e as Error).message } finally { busy = false } }
  $effect(() => { void app.revision; void app.work; untrack(read) })
  const groups = $derived(byReason(got?.files ?? [])), trying = $derived((got?.files ?? []).filter(f => f.trying).length)
</script>
<div class="head"><a class="back" href="#/health"><Icon name="back" />Health</a></div>
<div class="head"><h1>Files that can’t be read</h1>{#if got?.files.length}<button class="do" disabled={busy || trying === got.files.length} onclick={() => again()}>Try all again</button>{/if}</div>
<p class="mock ur-lead">Alcova found these files, but couldn’t read them as videos. Nothing was changed or removed.</p>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
{#each got?.away ?? [] as a, i (i)}<p class="ur-away" role="status"><b>A folder of {a.library} can’t be reached</b><small>Is its disk connected? {num(a.files)} {a.files === 1 ? 'file' : 'files'} in it couldn’t be read before.</small></p>{/each}
{#if got && !got.total && !got.away.length}<p class="ur-none" role="status"><Icon name="check" />Every file can be read.</p>{/if}
{#if trying}<p class="mock" role="status">Trying {num(trying)} {trying === 1 ? 'file' : 'files'} again. One that can be read leaves the list.</p>{/if}
{#each groups as [reason, files] (reason)}
  <section class="ur-group" aria-label={REASONS[reason][0]}><h2>{REASONS[reason][0]} <small>{num(files.length)}</small></h2><p class="mock">{REASONS[reason][1]}</p>
    <ul>{#each files as f (f.id)}<li>
      <div><b>{f.name}</b><small>{placeOf(f)}</small><small>{bytes(f.size)} · {f.trying ? 'Trying again…' : `Tried ${ago(f.tried_at)}`}{#if f.scene}{' · '}<a href="#/scene/{f.scene}">Open its scene</a>{/if}</small>
        {#if f.said}<details><summary>Show the message</summary><code>{f.said}</code></details>{/if}</div>
      <button class="do" disabled={busy || f.trying} aria-label="Try {f.name} again" onclick={() => again([f.id])}>Try again</button>
    </li>{/each}</ul>
  </section>{/each}
{#if got && got.total > got.files.length}<p class="mock">{cantRead(got.total)}. The {num(got.files.length)} tried last are shown.</p>{/if}
<style>
  .ur-lead { max-width: 640px; margin: -4px 0 16px; }
  .ur-away, .ur-group { margin-bottom: 14px; padding: 16px; border-radius: calc(16px * var(--rs)); background: var(--up); }
  .ur-away { display: grid; gap: 2px; }
  .ur-none { display: flex; align-items: center; gap: 10px; color: var(--dim); }
  .ur-none :global(svg) { width: 18px; height: 18px; color: #8fdfb0; }
  .ur-group h2 { margin: 0; }
  .ur-group ul { display: grid; gap: 14px; margin: 14px 0 0; padding: 0; list-style: none; }
  .ur-group li { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 16px; }
  .ur-group li > div { display: grid; flex: 1 1 260px; gap: 2px; min-width: 0; overflow-wrap: anywhere; }
  .ur-group li b { font-weight: 550; }
  .ur-group small, .ur-away small { color: var(--dim); }
  .ur-group a { color: inherit; text-decoration: underline; }
  .ur-group summary { width: fit-content; color: var(--dim); font-size: 14px; cursor: pointer; }
  .ur-group .do { background: var(--bg2); }
</style>
