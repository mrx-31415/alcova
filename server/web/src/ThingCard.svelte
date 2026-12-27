<script lang="ts">
  import type { Schemas } from './lib/api'
  import { time } from './lib/format'
  import Picture from './Picture.svelte'
  /** A moment a plugin's page shows, with what can be done with it as buttons, so a finger, a mouse and a remote all reach them. */
  let { t, actions, press, busy }: { t: Schemas['ScreenThing']; actions: string[]; press: (i: number) => void; busy: boolean } = $props()
  let pic = $state(true)
  const at = $derived(t.at ?? 0)
</script>
<article class="card thing">
  <a class="cover" href="#/scene/{t.scene.id}{t.at == null ? '' : `/${Math.floor(at)}`}" aria-label="{t.scene.title}{t.at == null ? '' : ` at ${time(at)}`}">
    <span class="pic">
      {#if pic && t.picture}<img src={t.picture} alt="" loading="lazy" decoding="async" onerror={() => (pic = false)} />{:else if t.scene.cover}<Picture hash={t.scene.cover} sizes="(max-width:760px) 94vw, 400px" />{/if}
      {#if t.at != null}<span class="len">{time(at)}</span>{/if}
    </span>
  </a>
  <div class="text">
    <h3>{t.scene.title}</h3>
    <p class="who">{t.scene.performers.slice(0, 3).map(p => p.name).join(', ')}</p>
  </div>
  {#if actions.length}<div class="tacts">{#each actions as a, i (i)}<button class="do" disabled={busy} aria-label="{a}: {t.scene.title}{t.at == null ? '' : ` at ${time(at)}`}" onclick={() => press(i)}>{a}</button>{/each}</div>{/if}
</article>
<style>
  .tacts { display: flex; flex-wrap: wrap; gap: 6px; padding: 0 12px 12px; }
  .tacts .do { flex: 1 1 auto; min-height: 40px; padding: 0 10px; font-size: 14px; box-shadow: inset 0 0 0 1.5px var(--line); }
</style>
