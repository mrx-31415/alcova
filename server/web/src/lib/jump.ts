/** Going through a video with a finger, in the player and where a moment is set: it turns around where it was put down. The closer to the middle, the finer. */
import { el } from './dom'
import { time } from './format'
const within = (x: number, a: number, b: number) => Math.max(a, Math.min(b, x))
/** How far from the middle each circle reaches. A fingertip has to fit in the small one, and both in a video on a phone held upright. */
export const RINGS = [{ name: 'Fine', to: 36 }, { name: 'Coarse', to: 72 }] as const
export type Speed = '' | (typeof RINGS)[number]['name']
/** Seconds for one turn. Nothing right at the middle, where a finger only trembles. Far away is for the line below the video.
    `was` is how it turned until now: the edge has to be crossed clearly, so that a turn along it doesn't switch back and forth. */
export function lap(r: number, was: Speed = ''): { seconds: number; name: Speed } {
  if (r < 12) return { seconds: 0, name: '' }
  return r >= RINGS[0].to + (was === 'Fine' ? 8 : was === 'Coarse' ? -8 : 0) ? { seconds: 45, name: 'Coarse' } : { seconds: 10, name: 'Fine' }
}
/** The shorter way round between two angles, as a part of a turn. */
export const turned = (a: number, b: number) => { const d = (b - a) / (2 * Math.PI); return d - Math.round(d) }
/** Seconds for each pixel two fingers slide on a touchpad, by how many pixels go by in a millisecond: slow is exact, fast goes far. */
export const pace = (speed: number) => 0.02 * within(speed / 0.5, 1, 10)
export const signed = (s: number) => (s < 0 ? '−' : '+') + (Math.abs(s) < 60 ? `${Math.abs(s).toFixed(Math.abs(s) < 10 ? 1 : 0)} s` : time(Math.abs(s)))

/** Frames that follow a finger: always the newest place, one question at a time, and the exact frame once the finger rests. */
export function follow(url: (at: number, exact: boolean, near: boolean) => string, show: (blob: Blob) => void) {
  let want = 0, small = false, busy = false, rest = 0, last = '', live = false, still = false
  async function ask(exact: boolean) {
    const at = want, u = url(at, exact, small && !exact)
    if (u === last) return
    busy = true
    try { const a = await fetch(u); if (a.ok) { const b = await a.blob(); if (live) { last = u; show(b) } } } catch { /* the small pictures are still there */ }
    busy = false
    if (live && (still ? !exact || want !== at : want !== at)) ask(still)
  }
  return {
    /** `near`: the steps are small, so a frame that is some seconds off is no use */
    to(at: number, near = false) { small = near; if (live && at === want) return; live = true; still = false; want = at; if (!busy) ask(false); clearTimeout(rest); rest = window.setTimeout(() => { still = true; if (!busy) ask(true) }, 160) },
    stop() { live = still = false; clearTimeout(rest); last = '' },
  }
}

/** Whether someone still has to be shown the wheel. Turning it twice is knowing it, and in the player three showings are enough. Kept on this device,
    for each place by itself: who knows it in the player may not expect it where a moment is set. */
export const unknown = (turned: number, shown = 0) => turned < 2 && shown < 3
const count = (k: string) => Number(localStorage[k]) || 0, more = (k: string) => { localStorage[k] = count(k) + 1 }

type Sheet = { url: string; w: number; h: number } | null
type With = {
  box: HTMLElement; video: HTMLVideoElement; len(): number
  /** Where a frame of the video is, if the server can make them */ frame: ((at: number, exact: boolean, near: boolean) => string) | null
  /** Where it would go, shown on the line; nothing when it is over */ aim(t: number | null): void
  /** Where a moment is set, which is not the player */ moment?: boolean; /** What it turns from, if not where the video is */ from?(): number
  go(t: number): void; /** The tap before this isn't one */ forget(): void
}
const TILES = 81, HOLD = 280
export function jumping({ box, video, frame, len, aim, go, forget, moment = false, from = () => video.currentTime }: With) {
  let sheet: Sheet = null, at = 0, start = 0, on = false, id = -1, x0 = 0, y0 = 0, hold = 0, angle: number | null = null, speed: Speed = '', began = 0, ended = -Infinity, settling = 0, url = '', looking = false, sliding = false
  const small = el('span', { class: 'shot' }), real = el('img', { class: 'jreal', alt: '', hidden: true }) as HTMLImageElement, big = el('b'), word = el('span'), hud = el('div', { class: 'jhud', hidden: true }, small, big, word)
  // The largest first, so that the smaller ones lie on it.
  const rings = [...RINGS].reverse().map(({ name, to }) => { const i = el('i', { 'data-said': name }); i.style.width = i.style.height = 2 * to + 'px'; return i })
  const dot = el('b'), ring = el('div', { class: 'jring', hidden: true, 'aria-hidden': 'true' }, ...rings, dot)
  // A faint wheel in the middle, for who doesn't know it is there. It never takes a tap.
  const faint = el('div', { class: 'jhint', hidden: true, 'aria-hidden': 'true' }, ...RINGS.toReversed().map(({ to }) => { const i = el('i'); i.style.width = i.style.height = 2 * to + 'px'; return i }), el('span', {}, matchMedia('(pointer: coarse)').matches ? 'Hold and turn' : 'Hold and turn, or slide two fingers'))
  const TURNED = moment ? 'wheelTurnedMoment' : 'wheelTurned'
  let leaving = 0
  const hint = (show: boolean) => { clearTimeout(leaving); faint.hidden = !(show && !on && unknown(count(TURNED))) }
  /** For a moment, after a finger paused the video. */
  const remind = () => {
    if (!frame || !unknown(count(TURNED), count('wheelShown'))) return
    hint(true); more('wheelShown'); leaving = window.setTimeout(() => hint(false), 2200)
  }
  // The frame fills the player, as if the video itself moved along. It stays until the video is there too.
  const clear = () => { clearTimeout(settling); settling = 0; real.hidden = true; video.removeEventListener('seeked', clear) }
  const frames = frame && follow(frame, b => { const old = url; real.src = url = URL.createObjectURL(b); real.decode().catch(() => {}).then(() => { if (looking) { real.hidden = false; small.hidden = true } if (old) URL.revokeObjectURL(old) }) })
  /** Shows where a finger is. */
  const look = (t: number, near: boolean) => { if (!looking) clear(); looking = true; frames?.to(Math.round(t * 10) / 10, near) }
  /** The finger is gone: on to there, or back to the video. */
  const settle = (t: number | null) => {
    looking = false; frames?.stop()
    if (t == null) return clear()
    video.addEventListener('seeked', clear); settling = window.setTimeout(clear, 2500); go(t)
  }
  const show = () => {
    hud.hidden = false
    // Small pictures only while there is no frame.
    small.hidden = !sheet || !real.hidden
    if (sheet && !small.hidden) { const i = Math.min(TILES - 1, Math.floor((TILES * at) / (len() || 1))), k = 130 / sheet.w; small.style.cssText = `width:130px;height:${sheet.h * k}px;background-size:900% 900%;background-image:url(${sheet.url});background-position:${12.5 * (i % 9)}% ${12.5 * Math.floor(i / 9)}%` }
    big.textContent = time(at); word.textContent = [at === start ? '' : signed(at - start), sliding ? '' : speed || 'Turn around here'].filter(Boolean).join(' · '); look(at, true); aim(at)
  }
  const begin = () => {
    clearTimeout(hold); on = true; at = start = from(); clear(); box.classList.add('jumping'); forget()
    try { box.setPointerCapture(id) } catch { /* a finger the browser no longer knows */ }
    const r = box.getBoundingClientRect(); ring.style.left = x0 - r.left + 'px'; ring.style.top = y0 - r.top + 'px'; ring.hidden = false
  }
  const over = (keep: boolean) => {
    clearTimeout(hold); id = -1
    if (!on) return
    on = sliding = false; angle = null; speed = ''
    if (at !== start || performance.now() - began > 450) ended = performance.now()
    hud.hidden = ring.hidden = true; box.classList.remove('jumping'); aim(null)
    if (keep && at !== start) more(TURNED)
    settle(keep && at !== start ? at : null)
  }
  const turn = (px: number, py: number) => {
    const dx = px - x0, dy = py - y0, l = lap(Math.hypot(dx, dy), speed), now = Math.atan2(dy, dx)
    if (speed && l.name && l.name !== speed) navigator.vibrate?.(10)
    speed = l.name
    if (!l.seconds) angle = null
    else { if (angle != null) at = within(at + turned(angle, now) * l.seconds, 0, Math.max(0, len() - 0.2)); angle = now }
    for (const i of rings) i.classList.toggle('on', i.dataset.said === speed)
    dot.hidden = !speed; dot.style.transform = `translate(${dx}px,${dy}px)`; show()
  }
  box.addEventListener('pointerdown', e => {
    hint(false)
    const finger = e.pointerType === 'touch'
    if (!(finger || (e.pointerType === 'mouse' && e.button === 0)) || !(e.target === video || (e.target as HTMLElement).closest('.shade,.big'))) return
    if (sliding) over(true)
    // A second finger is something else.
    if (id !== -1) return over(false)
    const r = box.getBoundingClientRect()
    // The phone's own gesture for going back starts at the edge.
    if (!len() || (finger && (e.clientX - r.left < 22 || r.right - e.clientX < 22))) return
    id = e.pointerId; began = performance.now(); x0 = e.clientX; y0 = e.clientY
    // Resting shows how it works, before anything moves.
    hold = window.setTimeout(() => { navigator.vibrate?.(12); begin(); turn(x0, y0) }, HOLD)
  })
  box.addEventListener('pointermove', e => {
    if (e.pointerId !== id) return
    if (!on) { if (Math.hypot(e.clientX - x0, e.clientY - y0) < 10) return; begin() }
    turn(e.clientX, e.clientY)
  })
  box.addEventListener('pointerup', e => { if (e.pointerId === id) over(true) })
  box.addEventListener('pointercancel', e => { if (e.pointerId === id) over(false) })
  // Two fingers sideways on a touchpad, or a mouse wheel with Shift. Up and down stay with the page, also when they are a little askew.
  let last = -Infinity, down = false, quiet = 0
  box.addEventListener('wheel', e => {
    if (e.ctrlKey || id !== -1 || !len()) return
    const unit = [1, 16, box.clientWidth][e.deltaMode], dx = e.deltaX * unit, dy = e.deltaY * unit, since = performance.now() - last
    if (!dx && !dy) return
    last = performance.now()
    if (since > 200) down = false
    if (!sliding) {
      down = Math.abs(dx) <= Math.abs(dy) * (down ? 2 : 1)
      if (down) return
      hint(false); on = sliding = true; began = last; at = start = from(); clear(); box.classList.add('jumping'); forget()
    }
    // Also keeps the browser from going back a page.
    e.preventDefault()
    at = within(at + dx * pace(Math.abs(dx) / within(since, 8, 100)), 0, Math.max(0, len() - 0.2)); show()
    clearTimeout(quiet); quiet = window.setTimeout(() => { if (sliding) over(true) }, 250)
  }, { passive: false })
  // The page doesn't scroll along.
  box.addEventListener('touchmove', e => { if (on && e.cancelable) e.preventDefault() }, { passive: false })
  box.addEventListener('contextmenu', e => { if (id !== -1) e.preventDefault() })
  // The click that follows a turn isn't a tap.
  box.addEventListener('click', e => { if (performance.now() - ended < 80) e.stopImmediatePropagation() }, { capture: true })
  video.after(real); box.append(faint, ring, hud)
  return { sheet(s: Sheet) { sheet = s }, look, settle, hint, remind, close() { hint(false); over(false); settle(null); if (url) URL.revokeObjectURL(url) } }
}
