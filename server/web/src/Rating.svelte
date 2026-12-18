<script lang="ts">
  /** My rating out of 10, kept as 1 to 100 so a tenth counts (as other tools read it).
   *  Tapping or dragging the stars snaps to halves; arrow keys move by a tenth; the score can be typed. 0 takes it away. */
  let { value, set }: { value: number | null | undefined; set: (r: number | null) => void } = $props()
  let over = $state<number | null>(null), typing = $state(false), field = $state<HTMLInputElement>(), down = false, wait: ReturnType<typeof setTimeout>
  const shown = $derived(over ?? value ?? 0)
  const fill = (s: number) => Math.max(0, Math.min(1, (shown - (s - 1) * 20) / 20)) * 100
  const say = (r: number) => `${(r / 10).toFixed(1).replace(/\.0$/, '')}/10`
  const put = (r: number) => { r = Math.max(0, Math.min(100, Math.round(r))); if (r !== (value ?? 0)) set(r || null) }
  const at = (e: PointerEvent) => { const b = (e.currentTarget as HTMLElement).getBoundingClientRect(); return Math.max(0, Math.min(100, Math.round(((e.clientX - b.left) / b.width) * 20) * 5)) }
  function key(e: Event) { const r = +(e.currentTarget as HTMLInputElement).value; over = r; clearTimeout(wait); wait = setTimeout(() => { over = null; put(r) }, 500) }
  function typed() { if (!field) return; const t = field.value.trim().replace(',', '.'); typing = false; if (t === '') return put(0); const n = +t; if (Number.isFinite(n)) put(n * 10) }
  $effect(() => { if (typing) field?.select() })
</script>
<div class="rate">
  <div class="stars5" role="presentation" onpointermove={e => { if (e.pointerType === 'mouse' || down) over = at(e) }} onpointerleave={() => { if (!down) over = null }}
    onpointerdown={e => { down = true; (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId); over = at(e) }}
    onpointerup={e => { if (!down) return; down = false; const r = at(e); over = null; put(r === (value ?? 0) ? 0 : r) }} onpointercancel={() => { down = false; over = null }}>
    {#each [1, 2, 3, 4, 5] as s (s)}<span class="st" style:--f="{fill(s)}%">★</span>{/each}
    <input type="range" min="0" max="100" step="1" value={value ?? 0} aria-label="My rating" aria-valuetext={value ? say(value) : 'Not rated'} oninput={key} tabindex="0" />
  </div>
  {#if typing}<input class="rtype" bind:this={field} inputmode="decimal" aria-label="My rating out of 10" value={value ? (value / 10).toString() : ''} onkeydown={e => { if (e.key === 'Enter') typed(); if (e.key === 'Escape') typing = false }} onblur={typed} />
  {:else}<button class="score" title="Type a rating" aria-label={value ? `My rating ${say(value)}, type another` : 'Type a rating'} onclick={() => (typing = true)}>{shown ? say(shown) : '–/10'}</button>{/if}
</div>
