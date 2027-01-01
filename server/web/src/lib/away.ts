/** Whether there was no server to answer, such as while it restarts, and not one that said no. */
export const away = (e: unknown) => { const p = e as { code?: string; status?: number }; return p.code === 'offline' || [502, 503, 504].includes(p.status ?? 0) }
/** How long to wait before asking again, in milliseconds, after so many misses before this one. Null once it took about a minute. */
export const next = (missed: number): number | null => missed > 31 ? null : missed < 3 ? 500 * 2 ** missed : 2000
