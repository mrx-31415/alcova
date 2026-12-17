"""Times in Chromium at desktop size."""
def sub(p,*rs):
    s=open(p).read()
    for a,b in rs:
        assert s.count(a)==1,(p,s.count(a),a[:80]); s=s.replace(a,b)
    open(p,'w').write(s)
sub('web/src/App.svelte',("  import Filters from","  import Browse from './Browse.svelte'\n  import Filters from"),
("panel = $state(false), jobs","panel = $state(false), browse = $state(false), jobs"),
("{ scene = 0; change({ q: ''","{ scene = 0; browse = false; change({ q: ''"),
("    <button class:on={panel}","    <button class:on={browse} aria-pressed={browse} onclick={() => browse = !browse}>Browse</button>\n    <button class:on={panel}"),
("<Grid {query} {revision} open={id => scene = id} bind:total bind:took /></div>","<Grid {query} {revision} open={id => scene = id} bind:total bind:took />{#if browse}<div class=\"over\"><Browse {query} {revision} {pick} /></div>{/if}</div>"),
(".grid { flex:1; min-width:0 }",".grid { flex:1; min-width:0; position:relative } .over { position:absolute; inset:0; background:var(--bg) }\n  @media (max-width:600px) { section { position:relative } section > :global(aside) { position:absolute; inset:0; z-index:2; width:100% } }"))
sub('web/src/Grid.svelte',("  function leave() {","""  // Touch screens can't hover, so once scrolling stops, the card nearest the middle plays.
  const touch = matchMedia('(hover: none)').matches
  $effect(() => {
    if (!touch) return
    const middle = Math.max(0, Math.min(total - 1, Math.floor((top + height / 2) / row) * cols)), s = pages.get(Math.floor(middle / PAGE))?.[middle % PAGE]
    hover = 0
    const t = setTimeout(() => hover = s?.id ?? 0, 600)
    return () => clearTimeout(t)
  })
  function leave() { if (touch) return"""),
("  function enter(id: number) {","  function enter(id: number) { if (touch) return"))
