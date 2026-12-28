<script module lang="ts">
  import { app } from './lib/state.svelte'
  /** A walk through the main screens for whoever reviews a change, started from Settings, Review tour. */
  const STOPS = [
    ['scenes', 'Browse scenes', 'Open Filter, apply one condition and clear it. Change Sort and reverse its direction.'],
    ['scenes', 'Open a scene', 'Pick any playable scene and use Play. Go back to check whether the list keeps your place. If the library is empty, choose Next.'],
    ['moments', 'Find a moment', 'Try filtering Moments. If one is available, open it and check that its scene starts at the marked time.'],
    ['performers', 'Find a performer', 'Search for a performer and open their page to see the scenes linked to them.'],
    ['tags', 'Browse the tag tree', 'Expand and collapse a tag group. Open a tag to see where it is used.'],
    ['settings/look', 'Check settings', 'Check that device settings fit the screen and that you can get back to the full settings list.'],
  ]
  const tour = $state({ step: -1 })
  export function startTour(step = 0) {
    tour.step = step
    app.panel = false
    location.hash = step < 0 ? '#/settings/review-tour' : '#/' + STOPS[step][0]
  }
</script>

<script lang="ts">
  let heading = $state<HTMLHeadingElement>()
  $effect(() => { if (tour.step >= 0) heading?.focus() })
</script>

{#if tour.step >= 0 && app.me?.administrator}
  <section class="review-tour" aria-label="Review tour">
    <small>Review tour · {tour.step + 1} of {STOPS.length}</small>
    <h2 tabindex="-1" bind:this={heading}>{STOPS[tour.step][1]}</h2>
    <p>{STOPS[tour.step][2]}</p>
    <div class="review-actions">
      <button class="do" onclick={() => startTour(-1)}>Exit tour</button>
      <button class="do" disabled={tour.step === 0} onclick={() => startTour(tour.step - 1)}>Back</button>
      {#if tour.step + 1 < STOPS.length}
        <button class="do main" onclick={() => startTour(tour.step + 1)}>Next</button>
      {:else}
        <button class="do main" onclick={() => startTour(-1)}>Finish</button>
      {/if}
    </div>
  </section>
{/if}

<style>
  .review-tour { margin: 0 0 16px; padding: 14px; background: var(--pane); border: 1px solid var(--line); border-radius: var(--r); }
  .review-tour small { color: var(--dim); }
  .review-tour h2 { margin: 2px 0; }
  .review-tour p { margin: 4px 0 10px; }
  .review-actions { display: flex; flex-wrap: wrap; gap: 6px; justify-content: flex-end; }
</style>
