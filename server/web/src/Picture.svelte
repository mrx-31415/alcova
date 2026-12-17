<script lang="ts">
  import { picture } from './lib/api'
  let { hash, sizes, gone }: { hash: string; sizes: string; gone?: () => void } = $props()
</script>
<img srcset={[480, 960, 1440].map(w => `${picture(hash, w)} ${w}w`).join()} {sizes} src={picture(hash, 960)} alt="" loading="lazy" decoding="async" onerror={gone} />
