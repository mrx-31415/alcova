import type { components } from '../api-types'
import { away, next } from './away'
export type Schemas = components['schemas']
/** What the server said when something didn't work. `code` is for programs, the message for people. */
export class Problem extends Error {
  constructor(public status: number, public code: string, message: string, public field: string | null) { super(message) }
}
/** Called when the server no longer knows who this is. */
export const on = { stranger: () => {}, /** Called after anything was changed. */ changed: () => {}, /** Called as a change is sent, with its answer to come. */ changing: (_answer: Promise<unknown>, _path: string) => {}, /** Called with how many questions wait for a server that is away. */ away: (_n: number) => {} }
// Questions with a body, such as a search, a lookup or only counting, change nothing.
const changes = (method: string, path: string, body?: unknown) => method !== 'GET' && !(body as { count?: unknown } | undefined)?.count && !/\/(me\/moods\/count|query|facets|filter-lists|names|search|look-up|pairs\/(from|show)|(scenes|moments)\/folders)$/.test(path)
/** While help shows an example on a page, nothing is sent that changes anything, whatever is pressed. */
export const only = { looking: false }
/** While a mood is changed with the filters, everything is asked as if no mood was on: what it leaves out could not be chosen otherwise. */
export const all = { on: false }
/** Answers about one thing that isn't in the mood this device is in. */
export const outside = new WeakSet<object>()
const looks = (method: string, path: string) => method === 'GET' || method === 'POST' && /\/(query|facets|filter-lists|names|places|playback|(scenes|moments)\/folders)$/.test(path)
export type How = {
  /** Whether it is asked again until there is an answer, while the server is away such as when it restarts. Only what changes nothing is,
   * unless this says otherwise: a change can have arrived though its answer didn't. */ retry?: boolean
  /** Is still sent when the page closes. */ keepalive?: boolean
  /** Asks for the whole library, whatever mood is on. */ whole?: boolean
}
function ask<T>(method: string, path: string, body?: unknown, how: How = {}): Promise<T> {
  if (only.looking && !looks(method, path)) return Promise.reject(new Problem(0, 'example', 'This is only an example', null))
  // What a plugin is asked can change something, whatever it is called.
  const retry = how.retry ?? (looks(method, path) && (method === 'GET' || !path.startsWith('/plugins/')))
  const answer = send<T>(method, path, body, how.keepalive ?? false, retry, how.whole ?? all.on)
  if (changes(method, path, body)) on.changing(answer, path)
  return answer
}
/** How many questions wait for their answer. */
export const waiting = { n: 0 }
async function send<T>(method: string, path: string, body: unknown, keepalive: boolean, retry: boolean, whole: boolean): Promise<T> {
  waiting.n++
  try { return await through<T>(method, path, body, keepalive, whole) }
  catch (e) { if (!retry || !away(e)) throw e; return await patient<T>(method, path, body, whole) }
  finally { waiting.n-- }
}
const held = new Map<string, Promise<unknown>>()
/** Asks until there is a server again. Many pages look every second or so: what waits already isn't asked twice. */
function patient<T>(method: string, path: string, body: unknown, whole: boolean): Promise<T> {
  const key = `${whole ? 'whole ' : ''}${method} ${path} ${body === undefined ? '' : JSON.stringify(body)}`, was = held.get(key)
  if (was) return was as Promise<T>
  const p = (async () => {
    for (let missed = 0; ; missed++) {
      await new Promise(r => setTimeout(r, next(missed)))
      try { return await through<T>(method, path, body, false, whole) } catch (e) { if (!away(e)) throw e }
      // The first misses are often over before they can be read.
      if (!missed) { said.add(key); on.away(said.size) }
    }
  })().finally(() => { held.delete(key); if (said.delete(key)) on.away(said.size) })
  held.set(key, p)
  return p
}
const said = new Set<string>()
async function through<T>(method: string, path: string, body: unknown, keepalive: boolean, whole: boolean): Promise<T> {
  let r: Response
  // A file goes as it is, such as a photo; anything else as JSON.
  const raw = body instanceof Blob
  try { r = await fetch('/api/v1' + path, { method, keepalive, headers: { ...(whole ? { 'alcova-mood': 'none' } : {}), ...(body === undefined ? {} : { 'content-type': raw ? body.type || 'application/octet-stream' : 'application/json' }) }, body: body === undefined ? undefined : raw ? body : JSON.stringify(body) }) }
  catch { throw new Problem(0, 'offline', "The server can't be reached", null) }
  const text = await r.text(), data = text ? (() => { try { return JSON.parse(text) } catch { return null } })() : null
  if (data && typeof data === 'object' && r.headers.get('alcova-mood') === 'outside') outside.add(data)
  if (r.ok) { if (changes(method, path, body)) on.changed(); return data as T }
  const e = data?.error
  if (e?.code === 'sign_in') on.stranger()
  const p = new Problem(r.status, e?.code ?? 'unknown', e?.message ?? `${r.status} ${r.statusText}`, e?.field ?? null)
  throw away(p) ? new Problem(r.status, 'offline', "The server can't be reached", null) : p
}
export const api = {
  get: <T>(path: string, how?: How) => ask<T>('GET', path, undefined, how),
  post: <T>(path: string, body: unknown, how?: How) => ask<T>('POST', path, body, how),
  put: <T = null>(path: string, body?: unknown) => ask<T>('PUT', path, body),
  /** Like patch, for what answers with the new state. */
  change: <T>(path: string, body: unknown) => ask<T>('PATCH', path, body),
  patch: (path: string, body: unknown) => ask<null>('PATCH', path, body),
  /** Sends a file, such as a photo, and answers with the new state. */
  upload: <T>(path: string, file: Blob) => ask<T>('PUT', path, file),
  delete: (path: string) => ask<null>('DELETE', path),
  /** Like delete, for what answers with the new state. */
  remove: <T>(path: string) => ask<T>('DELETE', path),
}
export const picture = (hash: string, w: number) => `/api/v1/pictures/${hash}?w=${w}`
/** A scene's cover in its player, which is about as wide as the window. In a large one it is the file itself, where that is fit for it. */
export const poster = (hash: string) => picture(hash, innerWidth * devicePixelRatio > 1200 ? 2560 : 960)
