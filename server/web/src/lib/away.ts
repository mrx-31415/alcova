/** Whether there was no server to answer, such as while it restarts. Alcova's own answers have a code, also when a plugin or another
 * service didn't answer it: asking again is for the page to decide then. */
export const away = (e: unknown) => { const p = e as { code?: string; status?: number }; return p.code === 'offline' || p.code === 'unknown' && [502, 503, 504].includes(p.status ?? 0) }
/** How long to wait before asking again, in milliseconds, after so many misses before this one: quickly at first, and less often after a minute. */
export const next = (missed: number) => missed < 3 ? 500 * 2 ** missed : missed < 32 ? 2000 : 5000
