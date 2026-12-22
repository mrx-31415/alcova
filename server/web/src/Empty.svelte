<script lang="ts">
  /** An empty page gets the arch, drawn in line in the main colour, above what to do next. */
  import type { Snippet } from 'svelte'
  let { text, children }: { text: string; children?: Snippet } = $props()
</script>
<div class="empty"><svg viewBox="0 0 48 48" aria-hidden="true"><path class="outer" d="M10 44V22a14 14 0 0 1 28 0v22" /><path class="inner" d="M18 44V31a6 6 0 0 1 12 0v13" /><path class="floor" d="M6 44h36" /></svg><p>{text}</p>{@render children?.()}</div>
