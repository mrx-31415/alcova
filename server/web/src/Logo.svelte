<script lang="ts">
  /** Two logos can be on a page at once, and each gradient needs its own id. */
  const uid = $props.id(), id = 'sheen-' + uid
</script>
<svg viewBox="0 0 24 24" aria-hidden="true"><defs><linearGradient {id} x1="0" y1="0" x2="0" y2="1"><stop class="lit" offset="0" /><stop offset=".55" /><stop offset="1" /></linearGradient></defs><path class="arch" fill="url(#{id})" fill-rule="evenodd" d="M4 22V11a8 8 0 0 1 16 0v11zM8.5 15.5v-4a3.5 3.5 0 0 1 7 0v4zm0 6.5v-4h7v4z" /></svg><b>Alcova</b>
