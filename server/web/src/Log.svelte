<script lang="ts">
  import { api, type Schemas } from './lib/api'
  import { num } from './lib/format'
  import { app } from './lib/state.svelte'
  /** The server's last lines, as they come, to see what it does and how long it takes. */
  let lines = $state.raw<Schemas['Line'][]>([]), last = 0, q = $state(''), level = $state('info'), wrong = $state(''), follow = $state(true), box = $state<HTMLElement>()
  let asked = ''
  async function read(fresh = false) {
    const key = level + '\n' + q
    if (fresh || key !== asked) { asked = key; last = 0; lines = [] }
    try {
      const r = await api.get<Schemas['Log']>(`/log?after=${last}&level=${level}&q=${encodeURIComponent(q)}&limit=1000`)
      if (key !== asked) return
      // Only what came since is asked for, so the list grows without starting over.
      lines = [...lines, ...r.lines].slice(-2000); last = r.last; wrong = ''
      if (follow && r.lines.length) requestAnimationFrame(() => box?.scrollTo({ top: box.scrollHeight }))
    } catch (e) { wrong = (e as Error).message }
  }
  $effect(() => { void level; void q; const t = setTimeout(() => read(true), 150); return () => clearTimeout(t) })
  $effect(() => { const t = setInterval(() => { if (!document.hidden) read() }, 2000); return () => clearInterval(t) })
  let over = $state('')
  async function startOver() { try { await api.delete('/server/timings'); over = 'Started over' } catch (e) { over = (e as Error).message } }
  const time = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })
</script>
<p class="hint2" id="s-log"><span class="sr">Log. </span>What the server did since it started: the last {num(5000)} lines. Times are in seconds.</p>
<div class="logbar">
  <input type="search" aria-label="Only lines with" placeholder="Only lines with…" bind:value={q} autocomplete="off" />
  <div class="seg" role="group" aria-label="Which lines">{#each [['info', 'All'], ['warn', 'Warnings'], ['error', 'Errors']] as [v, t] (v)}<button aria-pressed={level === v} onclick={() => (level = v)}>{t}</button>{/each}</div>
  <button class="flip" role="switch" aria-checked={follow} aria-label="Follow new lines" onclick={() => (follow = !follow)}><i></i></button><span class="fl">Follow</span>
</div>
{#if app.me?.timings}<div class="logbar" role="group" aria-label="Timings"><span class="hint2">Alcova keeps how long requests and pages take, without names or titles.</span><a class="do" href="/api/v1/server/timings?download=true" download="alcova-timings.json">Save timings</a><button class="do" onclick={startOver}>Start over</button><span class="hint2" role="status">{over}</span></div>{/if}
{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
<div class="log1" bind:this={box} role="log" aria-label="Log lines">{#each lines as l (l.n)}<div class="l {l.level}"><time>{time(l.at)}</time><span>{l.text}</span></div>{:else}<p class="hint2">{q ? 'No lines with these words' : 'Nothing yet'}</p>{/each}</div>
