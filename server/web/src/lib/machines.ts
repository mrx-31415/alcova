import type { Schemas } from './api'
/** Other computers that take plugins' heavy jobs. A machine joins with a setup line that works once, run on it. */
export type System = 'linux' | 'macos' | 'windows'
export const SYSTEMS: readonly (readonly [System, string])[] = [['linux', 'Linux'], ['macos', 'Mac (beta)'], ['windows', 'Windows (beta)']]
export const line = (j: Schemas['Joining'], on: System) => on === 'windows' ? `irm '${location.origin}${j.path}?on=windows' | iex` : `curl -fsSL ${location.origin}${j.path} | sh`
/** The page was opened under a name that only means something on this computer. */
export const local = ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)
export const system = (w: Schemas['Worker']) => { const s = w.system as { os?: string; arch?: string; gpu?: string | null }; return s.os ? [s.os === 'macos' ? 'Mac' : s.os[0].toUpperCase() + s.os.slice(1), s.arch, s.gpu ?? 'no graphics card'].join(', ') : '' }
