<script lang="ts">
  import { api, time, type Kind, type Scene } from './api'
  import PluginActions from './PluginActions.svelte'
  import { play } from './stream'
  let { id, close, pick }: { id: number; close: () => void; pick: (kind: Kind, id: number, name: string) => void } = $props()
  let s = $state<Scene>(), error = $state(''), unplayable = $state(''), how = $state(''), player = $state<HTMLVideoElement>(), dialog: HTMLDialogElement
  $effect(() => { dialog.showModal(); load() })
  const load = () => api<Scene>('/scenes/' + id).then(r => { if (s) Object.assign(s, r); else s = r }, e => error = e.message)
  $effect(() => { if (player) return play(player, id, e => unplayable = e, h => how = h) })
  function seek(t: number) { if (player) { player.currentTime = t; player.play().catch(() => {}) } }
</script>

<dialog bind:this={dialog} onclose={close} onclick={e => { if (e.target === dialog) dialog.close() }}>
  <div class="in">
    <header><h1>{s?.title ?? ''}</h1><button onclick={() => dialog.close()}>Close</button></header>
    {#if error}<p>Couldn't load the scene: {error}</p>{/if}
    {#if s}
      {#if s.file?.missing}<p class="bad">The file is missing from disk.</p>
      {:else}<!-- svelte-ignore a11y_media_has_caption --><video bind:this={player} controls autoplay playsinline data-how={how}></video>{/if}
      {#if unplayable}<p class="bad">Couldn't play this file ({s.file.video_codec}/{s.file.audio_codec}): {unplayable}</p>{/if}
      <p class="dim">{[s.date, time(s.duration), s.file && `${s.file.width}×${s.file.height} ${s.file.video_codec}`, s.rating && `${s.rating / 20}★`].filter(Boolean).join(' · ')}</p>
      <div class="names">
        {#if s.studio}<button onclick={() => pick('studio', s!.studio!.id, s!.studio!.name)}>{s.studio.name}</button>{/if}
        {#each s.performers as p (p.id)}<button onclick={() => pick('performers', p.id, p.name)}>{p.name}</button>{/each}
      </div>
      <PluginActions scene={id} done={load} />
      {#if s.details}<p class="details">{s.details}</p>{/if}
      {#if s.markers.length}<h2>Markers</h2><div class="names">{#each s.markers as m (m.id)}<button onclick={() => seek(m.seconds)}><span class="dim num">{time(m.seconds)}</span> {m.title}</button>{/each}</div>{/if}
      {#if s.tags.length}<h2>Tags</h2><div class="names">{#each s.tags as t (t.id)}<button onclick={() => pick('tags', t.id, t.name)}>{t.name}</button>{/each}</div>{/if}
    {/if}
  </div>
</dialog>

<style>
  dialog { width:min(1100px,100vw); max-width:none; max-height:100vh; margin:auto; padding:0; color:inherit; background:var(--panel); border:1px solid var(--line); border-radius:10px } dialog::backdrop { background:#000b }
  .in { padding:16px } header { display:flex; gap:12px; align-items:start; margin-bottom:12px } h1 { font-size:18px; margin:4px 0; flex:1; overflow-wrap:anywhere } h2 { font-size:14px; margin:18px 0 8px }
  video { width:100%; max-height:65vh; background:#000; border-radius:6px } .names { display:flex; flex-wrap:wrap; gap:6px } .names button { min-height:28px; padding:3px 9px } .details { max-width:75ch; white-space:pre-line } .bad { color:var(--bad) }
</style>
