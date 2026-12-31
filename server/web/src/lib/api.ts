import type { components } from '../api-types'
export type Schemas = components['schemas']
/** What the server said when something didn't work. `code` is for programs, the message for people. */
export class Problem extends Error {
  constructor(public status: number, public code: string, message: string, public field: string | null) { super(message) }
}
/** Called when the server no longer knows who this is. */
export const on = { stranger: () => {}, /** Called after anything was changed. */ changed: () => {}, /** Called as a change is sent, with its answer to come. */ changing: (_answer: Promise<unknown>, _path: string) => {} }
// Questions with a body, such as a search, a lookup or only counting, change nothing.
const changes = (method: string, path: string, body?: unknown) => method !== 'GET' && !(body as { count?: unknown } | undefined)?.count && !/\/(query|facets|filter-lists|names|search|look-up|pairs\/(from|show)|(scenes|moments)\/folders)$/.test(path)
/** While help shows an example on a page, nothing is sent that changes anything, whatever is pressed. */
export const only = { looking: false }
const looks = (method: string, path: string) => method === 'GET' || method === 'POST' && /\/(query|facets|filter-lists|names|places|playback|(scenes|moments)\/folders)$/.test(path)
function ask<T>(method: string, path: string, body?: unknown, keepalive = false): Promise<T> {
  if (only.looking && !looks(method, path)) return Promise.reject(new Problem(0, 'example', 'This is only an example', null))
  const answer = send<T>(method, path, body, keepalive)
  if (changes(method, path, body)) on.changing(answer, path)
  return answer
}
/** How many questions wait for their answer. */
export const waiting = { n: 0 }
async function send<T>(...asked: Parameters<typeof through>): Promise<T> { waiting.n++; try { return await through<T>(...asked) } finally { waiting.n-- } }
async function through<T>(method: string, path: string, body: unknown, keepalive: boolean): Promise<T> {
  let r: Response
  // A file goes as it is, such as a photo; anything else as JSON.
  const raw = body instanceof Blob
  try { r = await fetch('/api/v1' + path, { method, keepalive, headers: body === undefined ? {} : { 'content-type': raw ? body.type || 'application/octet-stream' : 'application/json' }, body: body === undefined ? undefined : raw ? body : JSON.stringify(body) }) }
  catch { throw new Problem(0, 'offline', "The server can't be reached", null) }
  const text = await r.text(), data = text ? (() => { try { return JSON.parse(text) } catch { return null } })() : null
  if (r.ok) { if (changes(method, path, body)) on.changed(); return data as T }
  const e = data?.error
  if (e?.code === 'sign_in') on.stranger()
  throw new Problem(r.status, e?.code ?? 'unknown', e?.message ?? `${r.status} ${r.statusText}`, e?.field ?? null)
}
export const api = {
  get: <T>(path: string) => ask<T>('GET', path),
  post: <T>(path: string, body: unknown, keepalive?: boolean) => ask<T>('POST', path, body, keepalive),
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
