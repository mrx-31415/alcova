import type { Schemas } from './api'
import { num } from './format'
type File = Schemas['UnreadableFile']
/** What is wrong with a file, in plain words, and what may help. */
export const REASONS: Record<Schemas['Reason'], [string, string]> = {
  gone: ['Not there', 'It was moved or deleted. The next look for files finds that out.'],
  not_allowed: ['No permission', 'Alcova may not open it. Change who may read the file, or its folder.'],
  empty: ['Empty', 'There is nothing in the file.'],
  cut_off: ['Cut off', 'The end is missing. A copy or a download may have stopped halfway.'],
  damaged: ['Damaged', 'It starts like a video, but what follows can’t be read.'],
  no_video: ['No video in it', 'It may be only sound, or pictures.'],
  unknown: ['Not a video', 'Or a kind of video Alcova doesn’t know.'],
  slow: ['Took too long', 'The disk may be busy or far away, or the file may be damaged.'],
  crashed: ['Reading it failed', 'The program that reads files stopped. That may not be the file’s fault.'],
  other: ['Couldn’t be read', 'The message below says more.'],
}
/** Of these there is something to say about what is in them, so they may go to the trash. The server looks again before it moves one. */
export const mayGo = (f: File) => ['empty', 'cut_off', 'damaged', 'no_video', 'unknown'].includes(f.reason)
/** Trying a file can take long, so they are sent a few at a time. */
export const inParts = (files: number[], size = 10) => Array.from({ length: Math.ceil(files.length / size) }, (_, i) => files.slice(i * size, (i + 1) * size))
/** Under their reasons, those with the most files first. */
export function byReason(files: File[]): [Schemas['Reason'], File[]][] {
  const m = new Map<Schemas['Reason'], File[]>()
  for (const f of files) { const l = m.get(f.reason); if (l) l.push(f); else m.set(f.reason, [f]) }
  return [...m].sort((a, b) => b[1].length - a[1].length)
}
export const placeOf = (f: File) => [f.library, ...f.folder.split('/').filter(Boolean)].join(' / ')
export const cantRead = (n: number) => `${num(n)} ${n === 1 ? 'file' : 'files'} can’t be read`
