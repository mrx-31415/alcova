/** Every settings page and what is on it, for the menu and for finding one setting. A new setting gets a line here. */
export type Need = 'administrator' | 'portraits' | 'lists' | 'signing-in' | 'app'
/** `words` are its help, its choices and what else people call it. `id` is the row on the page: id="s-…". */
export type Setting = { id: string; name: string; words: string; needs?: Need; /** Only on the page in some states, such as once a database has a key. */ sometimes?: true }
export type Section = { id: string; name: string; icon: string; /** What is on it, in a few words */ about: string; words: string; /** Any one of several is enough. */ needs?: Need | Need[]; /** Not in the menu, which links to it elsewhere. */ unlisted?: true; settings: Setting[] }
export const PARTS: { name: string; sections: Section[] }[] = [
  { name: 'Yours', sections: [
    { id: 'look', name: 'Look', icon: 'mode', about: 'Colours, theme, cards and size', words: 'appearance style design display', settings: [
      { id: 'colours', name: 'Colours', words: 'dark light mode night day automatic like the device colors' },
      { id: 'theme', name: 'Theme', words: 'colours colors shape skin palette' },
      { id: 'own-theme', name: 'Make your own', words: 'theme custom edit colours colors accent font corners headings open a file toml download share' },
      { id: 'themes', name: 'More themes', words: 'shared community browse find a theme' },
      { id: 'backdrop', name: 'Backdrop', words: 'background behind the page pattern grain wallpaper adjust shuffle strength movement parallax mirrored' },
      { id: 'cards', name: 'Cards', words: 'layout how scenes are laid out in lists grid' },
      { id: 'size', name: 'Size', words: 'small medium large bigger smaller cards zoom columns' },
    ] },
    { id: 'playback', name: 'Playback', icon: 'play', about: 'Scene previews and autoplay', words: 'play video', settings: [
      { id: 'previews', name: 'Enable scene previews', words: 'hover video clip play under the mouse' },
      { id: 'autoplay', name: 'Play scenes automatically', words: 'autoplay start playback video' },
      { id: 'portraits', name: 'Moving portraits', words: 'always on hover or focus never performers photos animated plugin', needs: 'portraits' },
    ] },
    { id: 'sfw', name: 'SFW mode', icon: 'hide', about: 'What is covered, and when', words: 'safe for work privacy', settings: [
      { id: 'sfw', name: 'SFW mode', words: 'safe for work privacy covers pictures turns the sound off mute alt s shortcut' },
      { id: 'pictures', name: 'Pictures', words: 'blurred hidden blur hide images' },
      { id: 'words', name: 'Cover titles and names too', words: 'text hide blur' },
      { id: 'peek', name: 'Show what the mouse is on', words: 'hover reveal peek uncover' },
      { id: 'start', name: 'Start in SFW mode', words: 'each new tab opens covered default always' },
    ] },
    { id: 'taste', name: 'Taste', icon: 'heart', about: 'Who and what you want to see', words: 'preferences likes interests', settings: [
      { id: 'genders', name: 'Show performers who are', words: 'gender women men trans intersex non-binary hide list' },
      { id: 'lists', name: 'Lists for you', words: 'recommendations suggestions curator recommended', needs: 'lists' },
    ] },
    { id: 'moods', name: 'Moods', icon: 'mood', about: 'What you feel like watching now', words: 'filter everywhere hide leave out feeling only never', settings: [
      { id: 'make-mood', name: 'Make a mood', words: 'new add filter only never' },
    ] },
    { id: 'profiles', name: 'Profiles', icon: 'mood-two', about: 'Other ways in, for who is watching', words: 'user account guest living room company limit hide', settings: [
      { id: 'switch', name: 'Switch profile', words: 'change use other device' },
      { id: 'make', name: 'Make a profile', words: 'new add limit only never' },
    ] },
    { id: 'account', name: 'Account', icon: 'people', about: 'Name, password and devices', words: 'profile user me', settings: [
      { id: 'name', name: 'Name', words: 'username rename' },
      { id: 'password', name: 'Password', words: 'change choose old new security sign in login' },
      { id: 'devices', name: 'Signed-in devices', words: 'my devices sessions sign out phone computer tv log out' },
      { id: 'pair', name: 'Sign in a device', words: 'tv app code pair pairing link connect phone television qr' },
      { id: 'sign-out', name: 'Sign out', words: 'log out logout leave', needs: 'signing-in' },
    ] },
    { id: 'help', name: 'Help', icon: 'help', about: 'Tours, the guide, report a problem', words: 'support how to learn', unlisted: true, settings: [
      { id: 'tour', name: 'Quick tour', words: 'help guide start introduction look around where things are' },
      { id: 'pages', name: 'How pages work', words: 'help tutorial guide learn explain filters matching moments duplicates tidy tags background work stash move edit' },
      { id: 'guide', name: 'The guide', words: 'help manual documentation instructions steps' },
      { id: 'report', name: 'Report a problem or ask for something', words: 'github issue bug feature request feedback contact support' },
    ] },
    { id: 'api', name: 'API', icon: 'out', about: 'Keys for scripts and other apps', words: 'developer requests', settings: [
      { id: 'keys', name: 'API keys', words: 'token scripts apps access make key remove' },
      { id: 'explorer', name: 'API explorer', words: 'requests developer documentation' },
    ] },
  ] },
  { name: 'Library', sections: [
    { id: 'libraries', name: 'Folders and files', icon: 'scenes', about: 'Libraries, new files, trash', words: 'library libraries', needs: 'administrator', settings: [
      { id: 'folders', name: 'Add folder', words: 'library path directory videos disk remove location' },
      { id: 'check', name: 'Look for new files', words: 'scan every 5 minutes hourly nightly never schedule automatic how often' },
      { id: 'skip', name: 'Skip files and folders named', words: 'ignore exclude pattern' },
      { id: 'look', name: 'Look now', words: 'scan new files refresh rescan update' },
      { id: 'trash', name: 'Trash folder', words: 'delete remove duplicates move files that can go bin recycle' },
    ] },
    { id: 'metadata', name: 'Metadata', icon: 'tag', about: 'Databases, tag categories, links', words: 'details scrape', needs: 'administrator', settings: [
      { id: 'databases', name: 'Databases', words: 'stashdb api key add another order' },
      { id: 'link', name: 'Link scenes', words: 'fingerprints match stashdb database identify undo linking', sometimes: true },
      { id: 'categories', name: 'Tag categories', words: 'tags groups stashdb sort', sometimes: true },
      { id: 'new-files', name: 'When a scan finds new files', words: 'fill in ask me do nothing automatic look up details' },
      { id: 'file-names', name: 'If only the name of the file fits', words: 'filename suggest search match' },
      { id: 'add-performers', name: 'Add performers who are', words: 'gender women men trans intersex non-binary leave out' },
      { id: 'new-tags', name: "Add tags you don't have yet", words: 'new missing create stashdb labels' },
      { id: 'lookups', name: 'Look up scenes', words: 'library details automatic', sometimes: true },
      { id: 'icons', name: 'Show the icons of linked sites', words: 'links favicon privacy' },
    ] },
    { id: 'fields', name: 'Custom fields', icon: 'pen', about: 'Names, descriptions, removing', words: 'own keys values', needs: 'administrator', settings: [
      { id: 'scenes', name: 'Fields of scenes', words: 'custom key rename describe description hide remove delete put back' },
      { id: 'performers', name: 'Fields of performers', words: 'custom key rename describe description hide remove delete put back' },
    ] },
    { id: 'stash', name: 'Connect to Stash', icon: 'down', about: 'Copy, and keep in sync', words: 'import copy report migrate move address api key database file blobs folder', needs: 'administrator', settings: [
      { id: 'sync', name: 'Keep in sync', words: 'stash synchronise synchronize sync now how often', sometimes: true },
      { id: 'two-way', name: 'Two-way sync', words: 'stash send changes back both synchronise synchronize', sometimes: true },
      { id: 'leave', name: 'Move for good', words: 'stash leave end disconnect stop migrate only home', sometimes: true },
    ] },
  ] },
  { name: 'Server', sections: [
    { id: 'work', name: 'Background work', icon: 'work', about: 'Jobs, pictures, other computers', words: 'jobs queue tasks progress recently done failed', needs: 'administrator', settings: [
      { id: 'pause', name: 'Pause', words: 'stop jobs resume' },
      { id: 'previews', name: 'Previews of scenes', words: 'make generate video clips under the mouse' },
      { id: 'moment-length', name: 'Length of moment clips', words: 'seconds duration longer shorter preview markers video custom' },
      { id: 'whole-moments', name: 'Moments that last longer', words: 'end time whole entire duration cap clips markers' },
      { id: 'remake-clips', name: 'Clips made before', words: 'remake regenerate again redo length moments markers', sometimes: true },
      { id: 'sprites', name: 'Pictures for the timeline', words: 'sprites thumbnails scrubber generate' },
      { id: 'make', name: 'Make what is missing', words: 'generate pictures previews' },
      { id: 'power', name: 'How hard may the server work?', words: 'use the computer cpu power speed gently normally fully performance load threads' },
      { id: 'night', name: 'Only at night', words: 'schedule hours time makes pictures' },
      { id: 'busy', name: 'This server', words: 'machine status processor memory ram gpu graphics card busy usage' },
      { id: 'machines', name: 'Other computers', words: 'add worker machine remote gpu graphics card plugins windows mac linux' },
    ] },
    { id: 'plugins', name: 'Plugins', icon: 'plug', about: 'What is installed, and more to add', words: 'extensions addons add-ons permissions', needs: 'administrator', settings: [
      { id: 'updates', name: 'Check for updates', words: 'newer version upgrade', sometimes: true },
      { id: 'sources', name: 'Where they come from', words: 'sources address install another source list more' },
    ] },
    { id: 'storage', name: 'Storage', icon: 'down', about: 'Where Alcova keeps its files', words: 'disk space folder directory location path nas network move data cache', needs: 'administrator', settings: [
      { id: 'all', name: 'Keep files in', words: 'folder location path directory nas network disk move everything data' },
      { id: 'previews', name: 'Previews', words: 'folder location clips moments generated' },
      { id: 'small', name: 'Small pictures', words: 'folder location thumbnails cache' },
      { id: 'pictures', name: 'Covers and photos', words: 'folder location images blobs' },
      { id: 'vectors', name: 'Visual index', words: 'folder location vectors embeddings search by picture' },
      { id: 'archive', name: 'Copies of Stash', words: 'folder location database archive backup' },
    ] },
    { id: 'system', name: 'System', icon: 'gear', about: 'Signing in, config file, log, speed', words: 'server', needs: ['administrator', 'app'], settings: [
      { id: 'ask', name: 'Ask for a password', words: 'signing in require sign in login security everyone', needs: 'administrator' },
      { id: 'lock', name: 'Lock this app', words: 'code pin pattern private phone android', needs: 'app' },
      { id: 'which-server', name: 'Server', words: 'address another other change phone android app', needs: 'app' },
      { id: 'config', name: 'Config file', words: 'configuration toml upload download backup listen address port', needs: 'administrator' },
      { id: 'log', name: 'Log', words: 'logs errors problems messages debug', needs: 'administrator' },
      { id: 'speed', name: 'Measure speed', words: 'slow fast performance timings profiling profiler bottleneck flame chart graph how long', needs: 'administrator' },
    ] },
    { id: 'review-tour', name: 'Review tour', icon: 'show', about: 'A walk through the main screens', words: 'guide walk through start', needs: 'administrator', unlisted: true, settings: [] },
  ] },
]
/** Where pages went that had an address of their own, so old links still open them. */
const MOVED: Record<string, string> = { people: 'taste/genders', 'account/genders': 'taste/genders', 'account/tour': 'help/tour', 'account/help': 'help/pages', devices: 'account/devices', keys: 'api/keys', log: 'system/log', config: 'system/config', access: 'system', 'look/previews': 'playback/previews', 'look/autoplay': 'playback/autoplay', 'look/portraits': 'playback/portraits' }
/** The parts of an address in Settings, or null when it is right already. */
export function moved(path: string[]): string[] | null {
  if (path[0] === 'moods') return ['settings', ...path]
  const to = path[0] === 'settings' && (MOVED[path.slice(1, 3).join('/')] ?? MOVED[path[1]])
  return to ? ['settings', ...to.split('/')] : null
}
export type Hit = { key: string; name: string; /** Where it is: the section, or the part for a whole section. */ under: string; href: string }
const plain = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase()
const split = (s: string) => plain(s).split(/[^\p{L}\p{N}]+/u).filter(Boolean)
/** How well one typed word fits: in the name first, then in what else it is called. 0 is not at all. */
function fits(word: string, name: string, words: string): number {
  const names = split(name)
  return names.includes(word) ? 5 : names.some(n => n.startsWith(word)) ? 4 : split(words).some(w => w.startsWith(word)) ? 2 : word.length > 2 && plain(name).includes(word) ? 1 : 0
}
/** Those named with every typed word, best first. */
export function named<T extends { name: string; words?: string }>(typed: string, all: readonly T[]): T[] {
  const asked = split(typed)
  return !asked.length ? [] : all.map(x => { const own = asked.map(w => fits(w, x.name, x.words ?? '')); return { x, score: own.every(Boolean) ? own.reduce((a, b) => a + b, 0) : 0 } })
    .filter(f => f.score).sort((a, b) => b.score - a.score).map(f => f.x)
}
export const allowed = (x: { needs?: Need | Need[] }, have: readonly Need[]) => !x.needs || [x.needs].flat().some(n => have.includes(n))
/** A plugin that is here, with its settings. Their ids are those of the rows on the page. */
export type Plugged = { id: string; name: string; words: string; settings: { id: string; name: string; words: string }[] }
/** The settings with every typed word, best first. The section may supply some of the words, not all, or its name would list everything in it. */
export function findSettings(typed: string, have: readonly Need[], plugged: readonly Plugged[] = []): Hit[] {
  const asked = split(typed), found: (Hit & { score: number })[] = []
  if (!asked.length) return []
  const add = (hit: Hit, name: string, words: string, section = '') => {
    const own = asked.map(w => fits(w, name, words)), all = own.map((n, i) => n || (fits(asked[i], section, '') ? 1 : 0))
    if (own.some(Boolean) && all.every(Boolean)) found.push({ ...hit, score: all.reduce((a, b) => a + b, 0) / asked.length + (split(name).join(' ') === asked.join(' ') ? 1 : 0) })
  }
  for (const p of PARTS) for (const s of p.sections) if (allowed(s, have)) {
    add({ key: s.id, name: s.name, under: p.name, href: '#/settings/' + s.id }, s.name, s.words)
    // A setting named as its section would be listed twice.
    for (const x of s.settings) if (x.name !== s.name && allowed(x, have)) add({ key: s.id + '/' + x.id, name: x.name, under: s.name, href: `#/settings/${s.id}/${x.id}` }, x.name, x.words, s.name)
  }
  // Also written as one word, and by its id.
  if (have.includes('administrator')) for (const p of plugged) {
    const also = `plugin ${p.id} ${split(p.name).join('')}`
    add({ key: 'plugins/' + p.id, name: p.name, under: 'Plugins', href: '#/settings/plugins/' + p.id }, p.name, `${also} ${p.words}`)
    for (const x of p.settings) add({ key: 'plugins/' + x.id, name: x.name, under: p.name, href: '#/settings/plugins/' + x.id }, x.name, x.words, `${p.name} ${also}`)
  }
  return found.sort((a, b) => b.score - a.score).map(({ score: _, ...hit }) => hit)
}
