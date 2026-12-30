<script lang="ts">
  /** Two versions of one picture, with a line between them that follows the finger or the mouse. */
  let { before, after, alt, small = false }: { before: string; after: string; alt: string; /** In a grid: all of the new one, and the old one only while it is touched */ small?: boolean } = $props()
  // svelte-ignore state_referenced_locally
  const rest = small ? 0 : 50
  let at = $state(rest), box = $state<HTMLElement>()
  const move = (e: PointerEvent) => { const r = box!.getBoundingClientRect(); at = Math.min(100, Math.max(0, ((e.clientX - r.left) / r.width) * 100)) }
  const over = () => { if (small) at = rest }
  function key(e: KeyboardEvent) {
    const by = { ArrowLeft: -5, ArrowRight: 5 }[e.key]
    if (!by) return
    e.preventDefault(); e.stopPropagation(); at = Math.min(100, Math.max(0, at + by))
  }
</script>
<div class="cmp" class:small style:--at="{at}%" bind:this={box} role="slider" tabindex="0" aria-label="Compare {alt}: how much of the old one shows" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(at)} onkeydown={key} onblur={over}
  onpointerdown={e => { box!.setPointerCapture(e.pointerId); move(e) }} onpointermove={e => { if (e.pointerType === 'mouse' || e.buttons) move(e) }} onpointerup={over} onpointercancel={over} onpointerleave={over}>
  <img src={after} alt="" draggable="false" loading="lazy" /><img class="old" src={before} alt="" draggable="false" loading="lazy" />{#if at > 0}<i class="ln"></i>{/if}
  {#if !small}<span class="lab">Now</span><span class="lab new">Sharper</span>{/if}
</div>
