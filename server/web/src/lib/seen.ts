/** Runs whose strip someone closed, on this device: the next run shows it again. */
const KEY = 'alcova.closed-runs'
const read = (): number[] => { try { return JSON.parse(localStorage[KEY] ?? '[]') } catch { return [] } }
export const closed = (run: number) => read().includes(run)
export const close = (run: number) => { localStorage[KEY] = JSON.stringify([...read().filter(r => r !== run), run].slice(-50)) }
