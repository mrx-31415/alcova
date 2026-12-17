import { blank, tidy, type Chip, type View } from './filter'
import { api, on, type Schemas } from './api'

/** Choices for this device, as the mockup kept them: "on" and "off" in local storage, shared between tabs. */
const light = matchMedia('(prefers-color-scheme:light)'), root = document.documentElement
class Device {
  mode = $state('dark'); sfw = $state(false); sfwPics = $state('blur'); sfwWords = $state(true); sfwPeek = $state(false); sfwStart = $state(false); previews = $state(true)
  dark = $state(true)
  constructor() { this.read(); addEventListener('storage', () => this.read()); light.onchange = () => this.read() }
  read() {
    const s = localStorage, yes = (k: string, first: boolean) => (s[k] == null ? first : s[k] === 'on')
    this.mode = s.mode ?? 'dark'; this.sfw = yes('sfw', false); this.sfwPics = s.sfwPics ?? 'blur'; this.sfwWords = yes('sfwWords', true); this.sfwPeek = yes('sfwPeek', false); this.sfwStart = yes('sfwStart', false); this.previews = yes('previews', true)
    this.dark = this.mode === 'auto' ? !light.matches : this.mode !== 'light'
    root.dataset.mode = this.dark ? 'dark' : 'light'; root.dataset.pics = this.sfwPics
    root.toggleAttribute('data-words', this.sfwWords); root.toggleAttribute('data-peek', this.sfwPeek); root.toggleAttribute('data-sfw', this.sfw)
  }
  set(k: string, v: string | boolean) { localStorage[k] = v === true ? 'on' : v === false ? 'off' : v; this.read() }
}
export const device = new Device()

const KEPT = 'alcova.scenes'
class Shown {
  /** The scenes page: kept for this tab, so a reload shows the same. */
  view = $state<View>(blank())
  /** The address after #/, in parts. */
  path = $state<string[]>([])
  panel = $state(false); finding = $state(false)
  status = $state<Schemas['Status'] | null>(null); me = $state<Schemas['Me'] | null>(null)
  trouble = $state('')
  constructor() {
    try { const v = JSON.parse(sessionStorage[KEPT] ?? 'null'); if (v?.sets?.length) this.view = { ...blank(), ...v } } catch { /* an old or broken one is no loss */ }
    this.read(); addEventListener('hashchange', () => this.read())
    on.stranger = () => { this.me = null; if (this.status) this.status.signed_in = false }
  }
  read() { this.path = location.hash.replace(/^#\/?/, '').split('/'); this.panel = false }
  get page() { return ['scene', 'settings', 'setup'].includes(this.path[0]) ? this.path[0] : 'scenes' }
  get set() { return this.view.sets[this.view.cur] }
  changed() { tidy(this.view); sessionStorage[KEPT] = JSON.stringify(this.view) }
  /** Shows the scenes with just this. */
  only(c: Omit<Chip, 'not'>) { this.view = blank(); this.view.sets[0].chips = [{ ...c, not: false }]; this.changed(); location.hash = '#/scenes'; scrollTo(0, 0) }
  words(q: string) { this.view = { ...blank(), q }; this.changed(); location.hash = '#/scenes' }
  async enter() {
    try {
      this.trouble = ''
      this.status = await api.get<Schemas['Status']>('/status')
      this.me = this.status.signed_in && !this.status.needs_setup ? await api.get<Schemas['Me']>('/me') : null
    } catch (e) { this.trouble = (e as Error).message }
  }
}
export const app = new Shown()
