/** The captions beside a video: which to show, and putting them on the player. */
import { api, type Schemas } from './api'
type Captions = Schemas['Captions']
/** "English", "English, forced", or "Captions" when the file doesn't say. */
export function called(c: Captions): string {
  let name = ''
  if (c.language) { name = c.language; try { name = new Intl.DisplayNames('en', { type: 'language' }).of(c.language) ?? name } catch { /* not one it knows */ } }
  return [name || 'Captions', c.note].filter(Boolean).join(', ')
}
/** The one after this, and after the last none. */
export const next = (on: number, many: number) => (on + 1 >= many ? -1 : on + 1)
/** The one to begin with: that of the language chosen last, if captions were on. */
export function first(all: Captions[], kept: string | null): number {
  if (kept == null) return -1
  return all.findIndex(c => (c.language ?? '') === kept)
}
const KEEP = 'alcova-captions'
/** Looks for captions once the video plays, as its folder is read for it. `ready` gets a button's work: the next one, by name. */
export function captions(v: HTMLVideoElement, id: number, ready: (turn: () => string) => void): () => void {
  let stopped = false
  const look = async () => {
    const all = await api.get<Captions[]>(`/scenes/${id}/captions`).catch(() => [] as Captions[])
    if (stopped || !all.length) return
    const tracks = all.map(c => {
      const t = document.createElement('track')
      t.kind = 'subtitles'; t.label = called(c); if (c.language) t.srclang = c.language
      t.src = `/api/v1/scenes/${id}/captions/${encodeURIComponent(c.file)}`
      // Above the player's buttons, unless the file says where. One that is on the screen already moves only once it is shown again, below.
      t.addEventListener('load', () => { for (const q of t.track.cues ?? []) if (q instanceof VTTCue && q.line === 'auto') q.line = -4; t.track.mode = 'hidden' })
      v.append(t)
      return t
    })
    let on = first(all, localStorage.getItem(KEEP))
    const show = () => tracks.forEach((t, i) => (t.track.mode = i === on ? 'showing' : 'disabled'))
    // Browsers choose for themselves right after tracks are added, and when the video is known. What was chosen here comes after that.
    const again = () => setTimeout(() => { if (!stopped) show() })
    again(); v.addEventListener('loadedmetadata', again, { once: true }); for (const t of tracks) t.addEventListener('load', again, { once: true })
    ready(() => { on = next(on, all.length); show(); if (on < 0) localStorage.removeItem(KEEP); else localStorage.setItem(KEEP, all[on].language ?? ''); return on < 0 ? 'Captions off' : called(all[on]) })
  }
  v.addEventListener('play', look, { once: true })
  return () => { stopped = true; v.removeEventListener('play', look) }
}
