<script lang="ts">
  import Picture from './Picture.svelte'
  let { name, hash, sizes }: { name: string; hash: string | null | undefined; sizes: string } = $props()
  let broken = $state(false)
</script>
<span class="photo">{#if hash && !broken}<Picture {hash} {sizes} gone={() => (broken = true)} />{:else}<span class="letter">{name[0]}</span>{/if}</span>
