<script lang="ts">
  import { api, type Job, type Jobs } from './api'
  let { jobs, close }: { jobs: Jobs | undefined; close: () => void } = $props()
  let error = $state('')
  const act = (path: string, body: unknown = {}) => api(path, body).then(() => error = '', e => error = e.message)
  const who = (j: { owner: string; kind: string }) => j.owner === 'core' ? j.kind : `${j.owner}: ${j.kind}`
  const ago = (t: number | null) => { const s = Math.max(0, Date.now() / 1000 - (t ?? 0)); return s < 60 ? 'just now' : s < 3600 ? `${Math.floor(s / 60)} min ago` : s < 86400 ? `${Math.floor(s / 3600)} h ago` : `${Math.floor(s / 86400)} d ago` }
  const done = $derived(Object.fromEntries((jobs?.bulk_done ?? []).map(b => [b.kind, b.done])))
</script>

<aside>
  <header><h1>Jobs</h1><button onclick={() => act('/scans', { mode: 'quick' })}>Scan</button><button onclick={() => act('/scans', { mode: 'full' })}>Full scan</button><button class="plain" aria-label="Close jobs" onclick={close}>×</button></header>
  {#if error}<p class="bad">{error}</p>{/if}
  {#if jobs}
    <h2>Running</h2>
    {#each jobs.running as j (j.id)}<div class="job"><div><b>{who(j)}</b> <span class="dim">{j.lane}</span><button class="plain end" onclick={() => act(`/jobs/${j.id}/cancel`)}>Cancel</button></div>
      {#if j.progress != null}<progress value={j.progress}></progress>{/if}{#if j.message}<div class="dim num">{j.message}</div>{/if}</div>
    {:else}<p class="dim">Nothing is running.</p>{/each}
    {#if jobs.queued.length}<h2>Waiting</h2>{/if}
    {#each jobs.queued as q (q.kind + q.owner + q.lane)}<div class="job"><div><b>{who(q)}</b> <span class="num">{q.count.toLocaleString()}</span> {#if q.owner === 'core' && done[q.kind]}<span class="dim num">{done[q.kind].toLocaleString()} done</span>{/if}
      <button class="plain end" onclick={() => act(`/jobs/kinds/${encodeURIComponent(q.kind)}/${q.paused ? 'resume' : 'pause'}`)}>{q.paused ? 'Resume' : 'Pause'}</button></div></div>{/each}
    {#if jobs.bulk_failed.length}<h2>Failed</h2>{/if}
    {#each jobs.bulk_failed as f (f.kind)}<div class="job"><div><b>{f.kind}</b> <span class="bad num">{f.count.toLocaleString()} {f.count === 1 ? 'file' : 'files'}</span><button class="plain end" onclick={() => act(`/jobs/kinds/${f.kind}/retry`)}>Retry all</button></div><div class="dim">For example: {f.error}</div></div>{/each}
    <h2>Recent</h2>
    {#each jobs.recent as j (j.id)}<div class="job"><div><b>{who(j)}</b> <span class={j.state === 'failed' ? 'bad' : 'dim'}>{j.state}, {ago(j.finished_at)}</span>{#if j.state !== 'done'}<button class="plain end" onclick={() => act(`/jobs/${j.id}/retry`)}>Retry</button>{/if}</div>
      {#if j.error ?? j.message}<div class="dim">{j.error ?? j.message}</div>{/if}</div>
    {:else}<p class="dim">No finished jobs yet.</p>{/each}
  {/if}
</aside>

<style>
  aside { width:min(380px,100vw); height:100%; overflow:auto; background:var(--panel); border-left:1px solid var(--line); padding:12px 16px }
  header { display:flex; gap:6px; align-items:center } h1 { font-size:16px; margin:0; flex:1 } h2 { font-size:13px; color:var(--dim); margin:18px 0 4px }
  .job { padding:6px 0; border-bottom:1px solid var(--line); overflow-wrap:anywhere } .job > div:first-child { display:flex; gap:8px; align-items:center } .end { margin-left:auto; min-height:28px; padding:2px 8px } progress { width:100%; height:6px; accent-color:var(--accent) } .bad { color:var(--bad) }
</style>
