import { offers, opens, type Time } from './screens'
import type { Need } from './settings'
import { addGroup, blank, closeGroup, dropGroup, each, either, loosen, switchedOff, target, tidy, whole, groups, type Chip, type Choice as Chosen, type Joined, type Part, type View } from './filter'
import { people, keep as keepPeople } from './people.svelte'
import { look, store, keep as keepTags } from './tags.svelte'
import { api, on, Problem, type Schemas } from './api'
import { slim, unpackTunes, type Tune } from './tune'
import { backdrop, cards, theme, type Backdrop, type Cards, type Choice, type Theme } from './themes'
import { check, put } from './page-theme'
import { moved } from './settings'
import type { Custom } from './custom'
import { unpack, withFile } from './own'

/** Choices for this device, as the mockup kept them: "on" and "off" in local storage, shared between tabs. */
const light = matchMedia('(prefers-color-scheme:light)'), root = document.documentElement
class Device {
  /** A ready-made theme; dark or light is mode, a choice of its own. */
  theme = $state<Choice>('aurora')
  /** Your own themes, from files kept on this device; one that no longer passes is left out. */
  own = $state.raw<{ id: string; text: string; from?: string; theme: Custom }[]>([])
  /** The one of them that was last used, and its place; null when there is none. */
  custom = $state<Custom | null>(null)
  customId = $state<string | null>(null)
  /** Working a file out asks the page for its base's colours, so it is done once for each. */
  #worked = new Map<string, ReturnType<typeof check>>()
  /** How scene cards are laid out. */
  cards = $state<Cards>('over')
  /** How big cards are in lists, apart from how they are laid out. */
  /** What is drawn behind the page; "theme" is what the theme has. */
  backdrop = $state<Backdrop>('theme')
  /** The one in use: "theme" is the theme's own glow, grid or grain. */
  behind = $state<Backdrop>('theme')
  /** How the one in use is set: by this person when they picked it, else by their own theme. */
  tune = $state<Tune>({})
  /** What the theme editor shows on the page while a theme is being made. */
  trying = $state<{ behind: Backdrop; tune: Tune } | null>(null)
  size = $state<'small' | 'medium' | 'large'>('medium')
  mode = $state('dark'); sfw = $state(false); sfwPics = $state('blur'); sfwWords = $state(true); sfwPeek = $state(false); sfwStart = $state(false); previews = $state(true); autoplay = $state(false)
  /** Moments in view play by themselves; off by default when the device asks for less motion or data. */
  clips = $state(true)
  /** Moving portraits that plugins made: always, when the mouse or focus is on one, or never; never by default when asking for less. */
  portraits = $state<'always' | 'hover' | 'never'>('hover')
  dark = $state(true)
  constructor() { this.read(); addEventListener('storage', () => this.read()); light.onchange = () => this.read() }
  read() {
    const s = localStorage, yes = (k: string, first: boolean) => (s[k] == null ? first : s[k] === 'on')
    const files = unpack(s.ownThemes, s.customTheme)
    if (s.customTheme) { if (!s.ownThemes) { s.ownThemes = JSON.stringify(files); s.ownTheme = files[0].id } s.removeItem('customTheme') }
    const all = files.flatMap(f => { const w = this.#worked.get(f.text) ?? check(f.text); this.#worked.set(f.text, w); return w.ok ? [{ ...f, theme: w.theme, css: w.css }] : [] }), used = all.find(x => x.id === s.ownTheme)
    this.own = all; this.custom = used?.theme ?? null; this.customId = used?.id ?? null
    // Each wears a name of its own, for its card; the one in use is also "custom", which first.js can put on the page.
    put('own-themes', all.length ? all.map(x => x.css.replaceAll('data-theme=custom', 'data-theme=own-' + x.id)).join('') : null)
    put('custom-theme', used?.css ?? null)
    if (used && s.customCss !== used.css) s.customCss = used.css
    this.theme = theme(s.theme, !!this.custom); this.mode = s.mode ?? 'dark'; this.sfw = yes('sfw', false); this.sfwPics = s.sfwPics ?? 'blur'; this.sfwWords = yes('sfwWords', true); this.sfwPeek = yes('sfwPeek', false); this.sfwStart = yes('sfwStart', false); this.previews = yes('previews', true); this.autoplay = yes('autoplay', false); this.clips = yes('clips', !(matchMedia('(prefers-reduced-motion:reduce)').matches || (navigator as { connection?: { saveData?: boolean } }).connection?.saveData))
    const less = matchMedia('(prefers-reduced-motion:reduce)').matches || !!(navigator as { connection?: { saveData?: boolean } }).connection?.saveData
    this.portraits = ['always', 'hover', 'never'].includes(s.portraits) ? s.portraits : less ? 'never' : 'hover'
    this.dark = this.mode === 'auto' ? !light.matches : this.mode !== 'light'
    root.dataset.mode = this.dark ? 'dark' : 'light'; root.dataset.theme = this.theme
    // first.js can't tell which are known, so what it reads is always one that is.
    this.cards = cards(s.cards, s.cardsNow); if (s.cards !== this.cards) s.cards = this.cards
    s.removeItem('cardsNow'); root.dataset.cards = this.cards
    // Until one is chosen, phones get large cards and bigger screens medium ones.
    this.size = ['small', 'medium', 'large'].includes(s.size) ? s.size : matchMedia('(max-width:760px)').matches ? 'large' : 'medium'; root.dataset.size = this.size
    this.backdrop = backdrop(s.backdrop, 'alcova') === s.backdrop ? s.backdrop : 'theme'
    const own = this.theme === 'custom' ? this.custom! : null, behind = backdrop(this.backdrop, own?.base ?? (this.theme as Theme), own?.shape.backdrop, !this.dark); this.behind = behind; this.tune = this.backdrop === 'theme' ? own?.tune ?? {} : unpackTunes(s.tunes)[behind] ?? {}; root.dataset.bg = this.trying?.behind ?? behind; if (s.bgNow !== behind) s.bgNow = behind
    root.dataset.pics = this.sfwPics
    root.toggleAttribute('data-words', this.sfwWords); root.toggleAttribute('data-peek', this.sfwPeek); root.toggleAttribute('data-sfw', this.sfw)
  }
  /** Keeps a theme on this device and uses it, if the file passes: a new one, or in place of the one it changes. Else says why and changes nothing. */
  keep(text: string, id?: string | null, from?: string): string[] {
    const r = check(text), s = localStorage
    if (!r.ok) return r.problems
    const kept = withFile(unpack(s.ownThemes), text, id, from)
    if (!kept) return ['There is no room for more themes. Remove one first']
    s.ownThemes = JSON.stringify(kept.list); this.wear(kept.id)
    return []
  }
  /** Sets a backdrop. It is then this person's pick, also when it was the theme's. */
  adjust(kind: Backdrop, tune: Tune) { localStorage.tunes = JSON.stringify({ ...unpackTunes(localStorage.tunes), [kind]: slim(kind, tune) }); this.set('backdrop', kind) }
  try(now: { behind: Backdrop; tune: Tune } | null) { this.trying = now; root.dataset.bg = now?.behind ?? this.behind }
  /** Uses one of your own. */
  wear(id: string) { localStorage.ownTheme = id; localStorage.theme = 'custom'; this.read() }
  forget(id: string) {
    const s = localStorage
    s.ownThemes = JSON.stringify(unpack(s.ownThemes).filter(x => x.id !== id))
    if (s.ownTheme === id) { s.removeItem('ownTheme'); s.removeItem('customCss'); if (s.theme === 'custom') s.theme = 'aurora' }
    this.read()
  }
  set(k: string, v: string | boolean) { localStorage[k] = v === true ? 'on' : v === false ? 'off' : v; this.read() }
}
export const device = new Device()

const KEPT = 'alcova.scenes', KEPT_MOMENTS = 'alcova.moments'
class Shown {
  /** The scenes page: kept for this tab, so a reload shows the same. */
  scenes = $state<View>(blank())
  /** The moments page has its own, kept the same way. */
  moments = $state<View>(blank())
  /** What the filters show and change: the moments' on their page, else the scenes'. */
  get view() { return this.page === 'moments' ? this.moments : this.scenes }
  set view(v: View) { if (this.page === 'moments') this.moments = v; else this.scenes = v }
  /** What was shown before a quick look from elsewhere, such as at scenes without a file. It comes back when that look is over. */
  #before: View | null = null
  /** What decides which settings there are for me. */
  get rights(): Need[] {
    const all: [Need, unknown][] = [['administrator', this.me?.administrator], ['portraits', this.me?.made_by.some(m => m.kind === 'portrait-clip')], ['lists', this.me?.made_by.some(m => m.kind === 'recommendations')], ['signing-in', this.status?.sign_in]]
    return all.filter(([, yes]) => yes).map(([n]) => n)
  }
  /** What is typed in the bar while in Settings. */
  setting = $state('')
  /** The same for the studios. */
  studio = $state('')
  /** And for the collections. */
  collection = $state('')
  /** The address after #/, in parts. */
  path = $state<string[]>([])
  panel = $state(false); finding = $state(false)
  /** What several plugins offer to do with one thing, while someone chooses */
  offering = $state.raw<{ name: string; href: string }[] | null>(null)
  offers(place: Schemas['OfferPlace']) { return offers(this.me?.screens, place) }
  /** Does what a plugin offers here, or asks which if there are several. */
  offer(place: Schemas['OfferPlace'], t: Time) { const l = this.offers(place).map(o => ({ name: o.name, href: opens(o, t) })); if (l.length > 1) this.offering = l; else if (l[0]) location.hash = l[0].href }
  status = $state<Schemas['Status'] | null>(null); me = $state<Schemas['Me'] | null>(null)
  trouble = $state('')
  /** The account was just made, and the rest of the setup follows. */
  setting_up = $state(false)
  /** Go up when the library, or the work in the background, has something new to show. */
  revision = $state(0); work = $state(0)
  /** New scenes that wait for someone. */
  fresh = $state(0)
  #counting = 0
  /** Counts them again soon. Work can report something many times a second. */
  count() { if (this.me?.can_edit) this.#counting ||= window.setTimeout(async () => { try { this.fresh = (await api.get<Schemas['NewCount']>('/new-scenes/count')).scenes } catch { /* the next one counts again */ } finally { this.#counting = 0 } }, this.work ? 800 : 0) }
  /** Asks again which plugins are on, and which stand still. */
  async plugins() { if (!this.me) return; try { const m = await api.get<Schemas['Me']>('/me'); if (this.me?.id === m.id) Object.assign(this.me, { made_by: m.made_by, screens: m.screens, pages: m.pages, stuck: m.stuck }) } catch { /* what is known stays */ } }
  /** The plugin that would make this if it didn't stand still. */
  stuck(kind: string) { return this.me?.made_by.some(m => m.kind === kind) ? undefined : this.me?.stuck.find(s => s.adds.includes(kind)) }
  jobs = $state.raw<Schemas['Jobs'] | null>(null)
  jobsError = $state('')
  #heard = false
  #jobsTimer = 0
  #jobsBusy = false
  #jobsAgain = false
  #jobsConnection = 0
  refreshJobs() {
    if (!this.me?.administrator || document.hidden) return
    if (this.#jobsBusy) { this.#jobsAgain = true; return }
    this.#jobsTimer ||= window.setTimeout(async () => {
      this.#jobsTimer = 0
      const me = this.me, connection = this.#jobsConnection
      if (!me?.administrator || document.hidden) return
      this.#jobsBusy = true
      const current = () => this.me === me && this.#jobsConnection === connection
      try {
        const jobs = await api.get<Schemas['Jobs']>('/jobs')
        if (current()) { this.jobs = jobs; this.jobsError = '' }
      } catch (e) {
        if (current()) {
          if (e instanceof Problem && e.status === 403) this.jobs = null
          this.jobsError = (e as Error).message
        }
      } finally {
        this.#jobsBusy = false
        if (this.#jobsAgain) { this.#jobsAgain = false; this.refreshJobs() }
      }
    }, 100)
  }
  #events: EventSource | null = null
  constructor() {
    try { const v = JSON.parse(sessionStorage[KEPT] ?? 'null'); if (v?.sets?.length) { const { before, ...view } = v; this.scenes = whole({ ...blank(), ...view }); this.#before = before ?? null } } catch { /* an old or broken one is no loss */ }
    try { const v = JSON.parse(sessionStorage[KEPT_MOMENTS] ?? 'null'); if (v?.sets?.length) this.moments = whole({ ...blank(), ...v }) } catch { /* the same */ }
    this.read(); addEventListener('hashchange', () => this.read())
    document.addEventListener('visibilitychange', () => this.listen())
    on.stranger = () => { this.me = null; this.filterOwner(); this.listen(); if (this.status) this.status.signed_in = false }
  }
  read() { if (this.grouping) this.grouped(true)
    const path = location.hash.replace(/^#\/?/, '').split('/'), now = moved(path)
    if (now) history.replaceState(history.state, '', '#/' + now.join('/'))
    this.path = now ?? path; this.panel = false
    // Opening one of its scenes and coming back is still the same look.
    if (this.#before && !['scenes', 'scene'].includes(this.page)) { this.scenes = this.#before; this.#before = null; this.changed() }
  }
  /** What the page with scenes for you is called: after the plugin that makes the lists, if one is on. */
  get forYou() { return this.me?.made_by.find(m => m.kind === 'recommendations')?.name ?? 'For you' }
  /** Plugins make pages in the background: which there are is asked again when that may have changed. */
  async morePages() { if (this.me) { const { pages, screens } = await api.get<Schemas['Me']>('/me'); if (this.me) { this.me.pages = pages; this.me.screens = screens } } }
  get page() { return ['scene', 'settings', 'setup', 'new', 'changes', 'results', 'performers', 'performer', 'tags', 'tag', 'studios', 'studio', 'collections', 'collection', 'health', 'moments', 'for-you', 'page', 'screen'].includes(this.path[0]) ? this.path[0] : 'scenes' }
  /** What the panel's choices go into. */
  get set() { return target(this.view) }
  /** The filter as it was before a group was changed, for Cancel. */
  #whole = $state.raw<View | null>(null)
  get grouping() { return !!this.#whole }
  /** Whether parts can be switched off, to see what the filter does without them. */
  why = $state(false)
  // On a wide screen the panel is always there; elsewhere it opens over the page.
  explain(on: boolean) { if (this.grouping) this.grouped(true); this.why = on; if (on && !matchMedia('(min-width:1080px)').matches) this.panel = true; if (!on) this.allOn() }
  allOn() { if (this.view.sets.some(s => switchedOff(s).length)) { this.view = whole($state.snapshot(this.view) as View); this.changed() } }
  /** Starts changing a group, a new one if none is named. */
  group(id?: number) {
    this.#whole ??= $state.snapshot(this.view) as View
    if (id == null) addGroup(this.view); else this.view.at = id
    this.changed()
  }
  /** What is chosen next is enough as well: this one and that go in a group together. */
  or(x: Part | Joined) {
    this.#whole ??= $state.snapshot(this.view) as View
    this.view.at = either(this.view, this.view.sets[this.view.cur], x).id
    this.changed()
  }
  /** Turns the word between two that are chosen: one of them is enough, or each has to fit. */
  either(a: Part | Joined, b: Part | Joined) { either(this.view, this.view.sets[this.view.cur], a, b); this.changed() }
  each(g: Chosen) { each(this.view, this.view.sets[this.view.cur], g); this.changed() }
  loosen(g: Chosen) { loosen(g); this.changed() }
  /** The part whose values are being changed, by its key, until the panel has opened it. */
  editing = $state('')
  /** Opens a part where it was chosen: in its own set or group, with the panel open where it isn't always. */
  edit(p: Part) {
    if (p.of) {
      if (this.grouping && this.view.at !== p.of.id) this.grouped(true)
      const at = this.view.sets.findIndex(s => s === p.of || groups(s).some(([g]) => g === p.of))
      if (at < 0) return
      this.view.cur = at; if (p.group) p.group.folded = false
      if (p.of.id != null && this.view.at !== p.of.id) { p.of.folded = false; this.group(p.of.id) } else this.changed()
    }
    if (!matchMedia('(min-width:1080px)').matches) this.panel = true
    this.editing = p.key
  }
  dropGroup(id: number) { dropGroup(this.view, id); if (this.view.at == null) this.#whole = null; this.changed() }
  /** Ends it: with what is chosen now, or as it was. */
  grouped(keep: boolean) {
    const was = this.#whole
    this.#whole = null
    if (keep || !was) closeGroup(this.view); else this.view = was
    this.changed()
  }
  applyFilter(v: View) { this.#whole = null; this.why = false; if (this.page === 'scenes') this.#before = null; this.view = v; this.changed() }
  /** One's own filter, while the help shows an example in its place. */
  #own: { page: 'scenes' | 'moments'; view: View; whole: View | null; why: boolean } | null = null
  /** Shows an example, which is never kept, or puts one's own filter back. */
  example(v: View | null, why = false) {
    if (v) {
      this.#own ??= { page: this.page === 'moments' ? 'moments' : 'scenes', view: $state.snapshot(this.view) as View, whole: this.#whole, why: this.why }
      this.#whole = null; this.why = why; this[this.#own.page] = structuredClone(v)
    } else if (this.#own) {
      const { page, view, whole, why } = this.#own
      this.#own = null; this[page] = view; this.#whole = whole; this.why = why; this.changed()
    }
  }
  changed() { tidy(this.view); if (this.#own) return; sessionStorage[KEPT] = JSON.stringify({ ...this.scenes, before: this.#before }); sessionStorage[KEPT_MOMENTS] = JSON.stringify(this.moments) }
  /** A quick look at the scenes with just this. */
  look(c: Omit<Chip, 'not'>) {
    const before = this.#before ?? $state.snapshot(this.scenes)
    this.scenes = blank('created_at'); this.scenes.sets[0].chips = [{ ...c, not: false }]
    this.#before = before; this.changed(); location.hash = '#/scenes'; scrollTo(0, 0)
  }
  /** Shows the scenes this view finds. */
  show(v: View) { this.#before = null; this.scenes = v; this.changed(); location.hash = '#/scenes'; scrollTo(0, 0) }
  /** Shows the scenes with just this. */
  only(c: Omit<Chip, 'not'>, page: 'scenes' | 'moments' = 'scenes') { this.#before = null; const v = blank(); v.sets[0].chips = [{ ...c, not: false }]; this[page] = v; this.changed(); location.hash = '#/' + page; scrollTo(0, 0) }
  words(q: string, page: 'scenes' | 'moments' = 'scenes') { this.#before = null; this[page] = { ...blank(), q }; this.changed(); location.hash = '#/' + page }
  /** Hears about changes while this page is looked at. A hidden one would use up one of the few connections a browser allows. */
  listen() {
    if (!this.me || document.hidden) {
      this.#events?.close(); this.#events = null; this.#jobsConnection++
      if (!this.me?.administrator) { this.jobs = null; this.jobsError = '' }
      return
    }
    if (this.#events && this.#events.readyState !== EventSource.CLOSED) return
    const e = (this.#events = new EventSource('/api/v1/events'))
    let wait = 0, newest = 0
    e.onopen = () => { if (this.#events === e) { this.#jobsConnection++; this.refreshJobs(); if (this.#heard && this.me?.administrator) this.plugins(); this.#heard = true } }
    e.onerror = () => { if (this.#events === e) this.#jobsConnection++ }
    e.onmessage = m => {
      const d = JSON.parse(m.data) as { library?: number; work?: boolean }
      if (d.work) { this.work++; this.count(); this.refreshJobs() }
      // While many files are read there is something new all the time; every other second is often enough.
      if (d.library != null) { newest = d.library; wait ||= window.setTimeout(() => { wait = 0; if (this.revision !== newest) this.revision = newest }, this.revision ? 1500 : 0) }
    }
  }
  // The next person using this tab must not inherit searches, tag names or saved choices.
  filterOwner() {
    const owner = String(this.me?.id ?? '')
    if (sessionStorage['alcova.filterOwner'] && sessionStorage['alcova.filterOwner'] !== owner) {
      this.#before = null; this.scenes = blank(); this.moments = blank(); this.changed()
      Object.assign(people, { q: '', sort: 'scenes', loved: false, who: null, f: {} }); keepPeople()
      Object.assign(look, { q: '', sort: 'scenes', view: 'groups', group: '', cats: [], only: [], under: [], above: [], uses: {}, open: [], bycat: true }); keepTags()
      this.studio = ''; this.collection = ''; store.all = null; store.done = null
    }
    sessionStorage['alcova.filterOwner'] = owner
  }
  async enter() {
    try {
      this.trouble = ''
      // Shown together: a status without the person looks like someone who has to sign in.
      const status = await api.get<Schemas['Status']>('/status'), me = status.signed_in && !status.needs_setup ? await api.get<Schemas['Me']>('/me') : null
      this.status = status; this.me = me
      this.jobs = null; this.jobsError = ''
      this.filterOwner(); this.listen(); this.count(); this.refreshJobs()
    } catch (e) { this.trouble = (e as Error).message }
  }
}
export const app = new Shown()

// A change to this file while the page is open would leave screens holding the old state: the page starts again instead.
if (import.meta.hot) import.meta.hot.accept(() => location.reload())
