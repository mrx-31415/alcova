/** Clips of moments: those in view play by themselves, a few loading at a time; the picture stays until a clip moves. */
const LOADING = 4
type One = { box: HTMLElement; url: string; due: boolean; v?: HTMLVideoElement; busy?: boolean; t?: number }
const all = new Map<HTMLElement, One>()
let loading = 0
function next() {
  for (const c of all.values()) {
    if (loading >= LOADING) return
    if (c.v || !c.due) continue
    const v = (c.v = document.createElement('video'))
    v.className = 'clip'; v.loop = true; v.muted = true; v.playsInline = true
    loading++; c.busy = true
    const done = () => { if (c.busy) { c.busy = false; loading--; next() } }
    v.addEventListener('playing', () => { v.classList.add('on'); done() }, { once: true })
    v.addEventListener('error', () => { v.remove(); done() }, { once: true })
    v.src = c.url; const len = c.box.querySelector('.len'); if (len) len.before(v); else c.box.append(v); v.play().catch(() => {})
  }
}
export function start(box: HTMLElement, url: string, wait: number) {
  if (all.has(box)) return
  const c: One = { box, url, due: false }
  all.set(box, c)
  c.t = window.setTimeout(() => { c.due = true; next() }, wait)
}
export function stop(box: HTMLElement) {
  const c = all.get(box)
  if (!c) return
  all.delete(box); clearTimeout(c.t)
  if (c.v) { c.v.pause(); c.v.remove(); c.v.removeAttribute('src'); c.v.load() }
  if (c.busy) { c.busy = false; loading--; next() }
}
