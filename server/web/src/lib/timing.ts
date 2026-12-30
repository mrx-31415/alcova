import { waiting } from './api'
// News, videos and what runs in the background aren't what a page waits for.
const ASIDE = /\/api\/v1\/(events|media|server\/|jobs|new-scenes\/count|visual\/indexing)/
const QUIET = 500, LONGEST = 15000
/** Tells the server how long each page took until it and the pictures in view were there. Only used while the server keeps timings. */
export function timePages(name: () => string) {
  let turn = 0, first = 0, last = 0
  const resources = new PerformanceObserver(l => { for (const e of l.getEntries() as PerformanceResourceTiming[]) if (!ASIDE.test(e.name)) last = Math.max(last, e.responseEnd) })
  resources.observe({ type: 'resource', buffered: true })
  const changes = new MutationObserver(l => { if (l.some(m => (m.target as Element).closest?.('#main'))) { last = performance.now(); first ||= last } })
  changes.observe(document.body, { childList: true, subtree: true })
  const loading = () => [...document.querySelectorAll<HTMLImageElement>('#main img')].some(i => { if (i.complete) return false; const b = i.getBoundingClientRect(); return b.width > 0 && b.bottom > 0 && b.top < innerHeight })
  async function follow(from: number, start = false) {
    const me = ++turn
    first = 0; last = from
    // Left, hidden or never at rest: that says nothing about the page.
    for (;;) {
      await new Promise(ok => setTimeout(ok, 50))
      const now = performance.now()
      if (me !== turn || document.hidden || now - from > LONGEST) return
      if (!waiting.n && now - last > QUIET && !loading()) break
    }
    const page = (start ? 'start ' : '') + name()
    // Straight to the server: through `api` it would count as a change to the library.
    fetch('/api/v1/server/timings/pages', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ page, first_ms: Math.max(0, (first || last) - from), done_ms: Math.max(0, last - from) }) }).catch(() => {})
  }
  const moved = () => void follow(performance.now())
  addEventListener('hashchange', moved)
  void follow(0, true)
  return () => { turn++; resources.disconnect(); changes.disconnect(); removeEventListener('hashchange', moved) }
}
