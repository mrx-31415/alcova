<script lang="ts">
  import { untrack } from 'svelte'
  import { linear } from 'svelte/easing'
  import { prefersReducedMotion, Tween } from 'svelte/motion'
  import { api, type Schemas } from './lib/api'
  import { ago, bytes, found, num, took } from './lib/format'
  import { app } from './lib/state.svelte'
  import { cantRead } from './lib/unreadable'
  import Folders from './Folders.svelte'
  /** Where the videos are, and looking for new ones. */
  type Library = Schemas['Library']
  let all = $state<Library[] | null>(null), scans = $state<Schemas['PastScan'][]>([]), set = $state<Schemas['Settings'] | null>(null), running = $state(false), unread = $state(0)
  let adding = $state<number | null>(null), sure = $state(''), skip = $state(''), wrong = $state(''), note = $state('')
  const missing = $derived((all ?? []).reduce((n, l) => n + l.missing, 0)), last = $derived(scans[0])
  async function read() {
    try {
      const [l, s, j, u] = await Promise.all([api.get<Library[]>('/libraries'), api.get<Schemas['PastScan'][]>('/scans'), api.get<Schemas['Jobs']>('/jobs'), api.get<Schemas['Unreadable']>('/files/unreadable')])
      all = l; scans = s; unread = u.total; running = j.running.some(r => r.kind === 'scan') || j.waiting.some(w => w.kind === 'scan' && !j.paused)
    } catch (e) { wrong = (e as Error).message }
  }
  async function settings(change?: Partial<Schemas['Settings']>) { set = change ? await api.change<Schemas['Settings']>('/settings', change) : await api.get<Schemas['Settings']>('/settings'); skip = set.skip }
  async function save(f: () => Promise<unknown>, done = '') { wrong = note = ''; sure = ''; try { await f(); note = done; await read() } catch (e) { wrong = (e as Error).message } }
  $effect(() => { void app.revision; void app.work; untrack(read) })
  /** The files counted so far. The numbers are the server's; only the steps between them are filled in. */
  const count = new Tween(0, { easing: linear })
  let counting = $state(false)
  const spin = (to: number, duration: number) => count.set(to, { duration: prefersReducedMotion.current ? 0 : duration })
  const look = (force = false) => save(async () => {
    const before = last?.id
    counting = true; spin(0, 0)
    try {
      await api.post('/scans', force ? { force } : {})
      for (;;) {
        const j = await api.get<Schemas['Jobs']>('/jobs'), now = j.running.find(r => r.kind === 'scan')
        if (!now && (j.paused || !j.waiting.some(w => w.kind === 'scan'))) break
        if (now?.files) spin(now.files, 150)
        await new Promise(r => setTimeout(r, 80))
      }
      await read()
      if (last && last.id !== before && !last.error) await spin(last.found.files, 350)
    } finally { counting = false }
  })
  settings().catch(e => (wrong = e.message))
  async function add(path: string) {
    // The first folder makes the first library.
    const id = adding || (await api.post<Schemas['MadeId']>('/libraries', { name: 'Videos' })).id
    adding = id
    await api.post(`/libraries/${id}/folders`, { path }); adding = null; note = 'Added. Its videos appear as they are read.'; await read()
  }
  const CHECK = [['often', 'Every 5 minutes'], ['hourly', 'Hourly'], ['nightly', 'Nightly'], ['never', 'Never']] as const
</script>
<h2>Folders and files</h2><p class="scope">For everyone on this server</p>
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}{#if note}<p role="status" class="mock">{note}</p>{/if}
{#if all && set}
  <div class="sets" id="s-folders">
    {#each all.length ? all : [{ id: 0, name: 'No videos yet', folders: [], scenes: 0, missing: 0, bytes: 0, everyone: true }] as l (l.id)}
      <div class="set1 tall library">
        <div><h3>{l.name}</h3><p>{l.id ? `${num(l.scenes)} scenes, ${bytes(l.bytes)}${l.everyone ? '' : ', only for chosen people'}` : 'Choose the folder your videos are in. Alcova finds them by itself.'}</p></div>
        <div class="lines">
          {#each l.folders as f (f.id)}<div><span><b class="path">{f.path}</b><small>{f.connected ? `${num(f.scenes)} ${f.scenes === 1 ? 'scene' : 'scenes'}` : "Can't be reached. Is its disk connected?"}</small></span>
            {#if sure === 'f' + f.id}<button class="do" onclick={() => (sure = '')}>Keep</button><button class="do danger" onclick={() => save(() => api.delete('/folders/' + f.id), 'Removed from the library. The files are still there.')}>Remove {num(f.scenes)} {f.scenes === 1 ? 'scene' : 'scenes'}</button>{:else}<button class="do" aria-label="Remove {f.path}" onclick={() => (sure = 'f' + f.id)}>Remove</button>{/if}</div>
            {#if sure === 'f' + f.id}<p class="before-removing">This takes its scenes out of Alcova, with their ratings and history. The files stay where they are.</p>{/if}{/each}
        </div>
        {#if adding === l.id}<Folders choose={add} cancel={() => (adding = null)} />{:else}<button class="do add" class:main={!l.folders.length} onclick={() => (adding = l.id)}>Add folder</button>{/if}
      </div>
    {/each}
  </div>
  {#if all.length}
    <h2>New files</h2>
    <div class="sets">
      {#if set.check === 'never'}<p class="first-look">Alcova isn't looking for new files yet. If Stash was told to skip some, name those first. Then choose how often to look.</p>{/if}
      <div class="set1 tall" id="s-check"><div><h3>Look for new files</h3><p>Looking is quick, also with a large library.</p></div><div class="seg wrap" role="group" aria-label="Look for new files">{#each CHECK as [v, t] (v)}<button aria-pressed={set.check === v} onclick={() => save(() => settings({ check: v }))}>{t}</button>{/each}</div></div>
      <form class="set1 tall" id="s-skip" onsubmit={e => { e.preventDefault(); save(() => settings({ skip }), 'Saved. It counts from the next time Alcova looks.') }}><div><h3>Skip files and folders named</h3><p>Separate them with commas. * stands for anything.</p></div><label class="fld"><textarea class="names" aria-label="Skip files and folders named" placeholder="*.part, sample*" bind:value={skip} rows={Math.min(8, Math.ceil(skip.length / 60) || 1)} autocapitalize="off" spellcheck="false"></textarea></label><button class="do add" disabled={skip === set.skip}>Save</button>
        {#if set.skip_patterns.length}<div class="more" role="group" aria-label="Skipped by where they are"><p>These rules from Stash look at the whole path, which a name can’t say. Alcova keeps to them too.</p><ul class="rules">{#each set.skip_patterns as p (p)}<li><code>{p}</code><button class="do" type="button" aria-label={`Stop skipping ${p}`} onclick={() => save(() => settings({ skip_patterns: set!.skip_patterns.filter(x => x !== p) }), 'Saved. Those files are found the next time Alcova looks through all folders.')}>Stop</button></li>{/each}</ul></div>{/if}</form>
      <div class="set1" id="s-look"><div><h3>Look now</h3>{#if counting}<p><b class="count">{num(Math.round(count.current))}</b> files checked</p><p>Looking…</p>
        {:else if running}<p>Looking…</p>{:else if !last}<p>Not looked yet</p>{:else if last.error}<p>{last.error}</p><p class="result">{ago(last.started_at)}</p>
        {:else}<p><b class="count">{num(last.mode === 'quick' ? last.found.folders : last.found.files)}</b> {last.mode === 'quick' ? 'folders' : 'files'} checked in {took(last.took_ms)}</p><p class="result">{ago(last.started_at)}: {found(last.found)}</p>{/if}{#if unread}<p>{cantRead(unread)}. <a href="#/health/unreadable">See why</a></p>{/if}</div>
        {#if last?.error?.includes('are gone') && !running && !counting}<button class="do danger" onclick={() => look(true)}>They are really gone</button>{/if}<a class="do" href="#/new">New scenes</a><button class="do" disabled={running || counting} onclick={() => look()}>Look now</button></div>
      <div class="set1" id="s-trash"><div><h3>Trash folder</h3><p>Lets administrators move files that can go, under <a href="#/health/duplicates/extra">Duplicates</a>, and <a href="#/health/unreadable">files that can’t be read</a>, to a folder named .alcova-trash in the library. They are deleted only when someone empties it. While this is off, Alcova never touches a video file.</p></div><button class="flip" role="switch" aria-checked={set.trash} aria-label="Trash folder" onclick={() => save(() => settings({ trash: !set!.trash }))}><i></i></button></div>
      {#if missing}<div class="set1 tall"><div><h3>{num(missing)} {missing === 1 ? 'scene has' : 'scenes have'} lost {missing === 1 ? 'its' : 'their'} file</h3><p>They keep their details, in case the files come back.{sure === 'missing' ? ' Removing them also removes their ratings and history.' : ''}</p></div>
        <div class="buttons">{#if sure === 'missing'}<button class="do danger" onclick={() => save(() => api.post('/scenes/forget-missing', {}), 'Removed')}>Remove {num(missing)}</button><button class="do" onclick={() => (sure = '')}>Keep</button>{:else}<button class="do" onclick={() => app.look({ kind: 'missing', id: 'file', name: 'File' })}>Show them</button><button class="do" onclick={() => (sure = 'missing')}>Remove them</button>{/if}</div></div>{/if}
    </div>
  {/if}
{/if}

<style>
  .names { width: 100%; min-height: 42px; padding: 9px 12px; border: 0; border-radius: calc(12px * var(--rs)); background: var(--up); color: var(--ink); resize: vertical; line-height: 1.5; field-sizing: content; } .more { grid-column: 1/-1; } .more p { margin: 0 0 4px; }
  .rules { grid-column: 1/-1; margin: 0; padding: 0; list-style: none; } .rules li { display: flex; align-items: center; justify-content: space-between; gap: 14px; padding: 6px 0; } .rules li + li { border-top: 1px solid var(--line); }
  code { min-width: 0; overflow-wrap: anywhere; font-size: 14px; }
</style>
