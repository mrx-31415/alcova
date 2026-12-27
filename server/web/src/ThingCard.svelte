<script lang="ts">
  import type { Schemas } from './lib/api'
  import { time } from './lib/format'
  import { icon } from './lib/screens'
  import Icon from './Icon.svelte'
  import Picture from './Picture.svelte'
  /** A moment a plugin's page shows, with what can be done with it as buttons, so a finger, a mouse and a remote all reach them. */
  let { t, actions, press, busy }: { t: Schemas['ScreenThing']; actions: Schemas['ScreenAction'][]; press: (i: number) => void; busy: boolean } = $props()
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
  <div class="under1">
  <div class="text">
    <h3>{t.scene.title}</h3>
    <p class="who">{t.scene.performers.slice(0, 3).map(p => p.name).join(', ')}</p>
  </div>
  {#if actions.length}<div class="tacts">{#each actions as a, i (i)}<button class="do" disabled={busy} aria-label="{a.name}: {t.scene.title}{t.at == null ? '' : ` at ${time(at)}`}" onclick={() => press(i)}>{#if a.icon}<Icon name={icon(a.icon)} />{/if}{a.name}</button>{/each}</div>{/if}
  </div>
</article>
<style>
  /* The picture is what counts: what can be done with it stays small, beside the name while there is room. */
  .under1 { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; padding-right: 10px; } .under1 .text { flex: 1 1 120px; min-width: 0; }
  .tacts { display: flex; flex-wrap: wrap; gap: 6px; padding: 8px 0 8px 10px; }
  .tacts .do { display: flex; align-items: center; gap: 4px; min-height: 36px; padding: 0 11px 0 8px; border-radius: 18px; font-size: 14px; }
  .tacts .do :global(svg) { width: 16px; height: 16px; }
  .thing:is(:hover, :focus-within) .tacts .do { background: var(--bg2); }
  @media (pointer: coarse) { .tacts .do { min-height: 42px; border-radius: 21px; padding: 0 13px 0 10px; } }
</style>
