<script lang="ts">
  import type { Schemas } from './lib/api'
  import { time } from './lib/format'
  import { at } from './lib/screens'
  import { app } from './lib/state.svelte'
  import Glimpse from './Glimpse.svelte'
  import Icon from './Icon.svelte'
  /** One moment: its picture, or the scene's cover while there is none, and its few seconds playing when in view. */
  let { m, edit }: { m: Schemas['MomentCard']; edit?: (id: number) => void } = $props()
  const offers = $derived(app.offers('moment')), named = $derived(offers.length > 1 ? 'More to do' : offers[0]?.name)
</script>
<article class="card mark1" data-id={m.id}>
  <Glimpse of="/api/v1/moments/{m.id}" at={m.seconds} href="#/scene/{m.scene.id}/{Math.floor(m.seconds)}" label="{m.title || m.scene.title} at {time(m.seconds)}" cover={m.scene.cover} />
  {#if offers.length}<button class="mcedit offer1" class:beside={edit} title={named} aria-label="{named}: {m.title || 'moment'} at {time(m.seconds)}" onclick={() => app.offer('moment', at(m.scene.id, m.seconds, m.end))}><Icon name={offers.length > 1 ? 'plug' : offers[0].icon} /></button>{/if}
  {#if edit}<button class="mcedit" aria-label="Edit {m.title || 'moment'}" onclick={() => edit(m.id)}><Icon name="pen" /></button>{/if}
  <div class="text">
    <h3>{m.title || 'Moment'}</h3>
    <p class="who">{#each m.scene.performers.slice(0, 3) as p, i (p.id)}{i ? ', ' : ''}<button onclick={() => app.only({ kind: 'performers', ...p }, 'moments')}>{p.name}</button>{/each}</p>
    <p class="from"><a href="#/scene/{m.scene.id}"><span>{m.scene.title}</span></a></p>
  </div>
</article>

<style>
  .beside { right: 36px; }
</style>
