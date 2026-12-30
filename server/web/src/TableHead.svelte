<script lang="ts">
  /** The headings over scenes in the table layout. Where the page can sort, those it can sort by are buttons. */
  import Icon from './Icon.svelte'
  let { sort, down, by }: { sort?: string; down?: boolean; by?: (field: string) => void } = $props()
  const COLUMNS = [['title', 'Title', ''], ['', 'Performers', 'c-who'], ['', 'Studio', 'c-studio'], ['date', 'Date', 'c-date'], ['duration', 'Length', 'c-num'], ['', 'Quality', 'c-num c-q'], ['', 'Moments', 'c-num c-m'], ['my.rating', 'Rating', 'c-num c-r']]
</script>
<div class="lhead"><span></span>{#each COLUMNS as [field, name, c] (name)}{#if by && field}<button class={c} class:on={sort === field} aria-label="Sort by {name.toLowerCase()}{sort === field ? (down ? ', now descending' : ', now ascending') : ''}" onclick={() => by(field)}>{name}{#if sort === field}<Icon name={down ? 'down' : 'up'} />{/if}</button>{:else}<span class={c}>{name}</span>{/if}{/each}</div>
