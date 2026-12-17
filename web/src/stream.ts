type Plan = { how: 'direct' | 'repack' | 'audio' | 'convert'; copy_video: boolean; copy_audio: boolean; mime: string; duration: number | null }
const AHEAD = 30, BEHIND = 60
// Phones from Apple only have the managed kind.
const Source: typeof MediaSource | undefined = (window as any).ManagedMediaSource ?? window.MediaSource
const can = (codec: string) => !!Source?.isTypeSupported(`video/mp4; codecs="${codec}"`)

/** Plays a scene with the least work for the server. Returns a function that stops it. */
export function play(v: HTMLVideoElement, id: number, failed: (why: string) => void, how: (h: string) => void): () => void {
  let stopped = false, stop = () => {}
  const start = async (hevc: boolean, ac3: boolean, force: boolean, at = 0) => {
    const p: Plan = await (await fetch(`/api/v1/scenes/${id}/playback?hevc=${hevc}&ac3=${ac3}`)).json()
    if (stopped) return
    how(force && p.how === 'direct' ? 'repack' : p.how)
    if (p.how === 'direct' && !force) {
      v.onerror = () => {
        const unable = v.error?.code === MediaError.MEDIA_ERR_SRC_NOT_SUPPORTED, t = v.currentTime
        console.warn('playing the file failed:', v.error?.message)
        v.onerror = null
        v.addEventListener('loadedmetadata', () => { if (t) v.currentTime = t; v.play().catch(() => {}) }, { once: true })
        // Firefox sometimes fails to read large files after a jump. Handing it the same video in
        // pieces avoids that. Convert only if the device can't play it after all.
        start(hevc && !unable, ac3 && !unable, true, t).catch(e => failed(e.message))
      }
      v.src = `/api/v1/scenes/${id}/stream`
    } else stop = feed(v, id, p, at, failed)
  }
  start(can('hvc1.1.6.L153.B0'), can('ac-3'), false).catch(e => failed(e.message))
  // Dropping the source stops the download; removing the element alone may not.
  return () => { stopped = true; v.onerror = null; stop(); v.removeAttribute('src'); v.load() }
}

function feed(v: HTMLVideoElement, id: number, p: Plan, at: number, failed: (why: string) => void): () => void {
  if (!Source) { failed('This browser is too old to play converted video.'); return () => {} }
  const ms = new Source(), url = URL.createObjectURL(ms)
  let run: AbortController | undefined, sb: SourceBuffer, wake = () => {}, asked = -1
  const buffered = (t: number) => { for (let i = 0; i < v.buffered.length; i++) if (t >= v.buffered.start(i) - .3 && t < v.buffered.end(i)) return v.buffered.end(i); return -1 }
  const idle = () => new Promise<void>(r => sb.updating ? sb.addEventListener('updateend', () => r(), { once: true }) : r())
  // One change to the buffer at a time, also when a jump starts a new download meanwhile.
  let last: Promise<unknown> = Promise.resolve()
  const change = (me: AbortController, f: () => void): Promise<void> => {
    const p = last.then(async () => { await idle(); if (me.signal.aborted) return; f(); await idle() })
    last = p.catch(() => {})
    return p
  }
  async function from(t: number) {
    asked = t; run?.abort(); wake()
    const me = run = new AbortController()
    try {
      const r = await fetch(`/api/v1/scenes/${id}/convert?start=${t}&copy_video=${p.copy_video}&copy_audio=${p.copy_audio}`, { signal: me.signal })
      if (!r.ok || !r.body) throw new Error(`${r.status} ${r.statusText}`)
      const read = r.body.getReader()
      // Forget half a piece from the previous place. What was loaded elsewhere would only use up
      // the browser's limited room.
      await change(me, () => { if (ms.readyState === 'open') sb.abort(); if (v.buffered.length) sb.remove(0, Infinity) })
      // Reaching the end shortens it to what was loaded.
      await change(me, () => { if (p.duration && ms.readyState === 'open' && ms.duration < p.duration) ms.duration = p.duration })
      for (;;) {
        const { done, value } = await read.read()
        if (me.signal.aborted) return
        if (done) { await change(me, () => { if (ms.readyState === 'open') ms.endOfStream() }); return }
        // Far enough ahead: stop reading, which makes the server stop working too.
        while (buffered(v.currentTime) - v.currentTime > AHEAD) { await new Promise<void>(r => wake = r); if (me.signal.aborted) return }
        for (;;) {
          try { await change(me, () => sb.appendBuffer(value)); break } catch (e) { if ((e as Error).name !== 'QuotaExceededError') throw e }
          // Full: drop what has been watched, or wait until more has been.
          if (me.signal.aborted) return
          const old = v.currentTime - 5
          if (v.buffered.length && v.buffered.start(0) < old) await change(me, () => sb.remove(0, old))
          else await new Promise<void>(r => wake = r)
          if (me.signal.aborted) return
        }
        if (v.buffered.length && v.currentTime - v.buffered.start(0) > BEHIND * 2) await change(me, () => sb.remove(0, v.currentTime - BEHIND))
      }
    } catch (e) { if (!me.signal.aborted) failed((e as Error).message) }
  }
  const seeking = () => { if (buffered(v.currentTime) < 0 && Math.abs(v.currentTime - asked) > .01) from(v.currentTime) }
  const progress = () => wake()
  ms.addEventListener('sourceopen', () => {
    try { sb = ms.addSourceBuffer(p.mime); if (p.duration) ms.duration = p.duration } catch (e) { return failed((e as Error).message) }
    v.addEventListener('seeking', seeking); v.addEventListener('timeupdate', progress)
    from(at)
  }, { once: true })
  v.disableRemotePlayback = true
  v.src = url
  return () => { run?.abort(); wake(); v.removeEventListener('seeking', seeking); v.removeEventListener('timeupdate', progress); URL.revokeObjectURL(url) }
}
