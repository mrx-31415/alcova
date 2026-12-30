import { api, type Schemas } from './api'
import { clear, demo, duplicates as twice, leaving, matching as arrived, moments as marks, tidy as twins, work as busy } from './demo.svelte'
import { tick } from 'svelte'
import { tried } from './tour.svelte'
import { example, steps } from './example'
import { fold, isOpen } from './folds.svelte'
import { num, time } from './format'
import { app } from './state.svelte'
import { load as loadTags } from './tags.svelte'
import { fill, seen, type Act } from './way'
/** One thing that is lit, with what is said about it. */
export type Stop = { id: string; /** What it points at, the first of these that shows */ at: string; title: string; says: string; /** What is lit can be tried */ live?: boolean; /** What is said goes above it, where what is below matters too */ above?: boolean; /** Gets the page ready for it */ ready?: () => void; /** What is pressed on the way there, after the one before */ way?: Act[] }
export type Help = 'matching' | 'filters' | 'moments' | 'edit' | 'duplicates' | 'tidy' | 'work' | 'leave'
type Page = { name: string; about: string; /** Only for those who may edit */ edits?: boolean; /** Only for administrators */ runs?: boolean; /** Where it can be shown. Things there may still be missing */ open: () => string | Promise<string>; /** What has to be there first */ first: string; stops: Stop[] | (() => Promise<Stop[]>); /** Puts back what the stops changed */ after?: () => void }
/** The part of a scene's page that was open before. */
let tab: string | null = null
/** Help with single pages. Each points at the real things there, and says no more than one needs to begin. */
export const GUIDES: Record<Help, Page> = {
  filters: { name: 'Filters', about: 'Combine choices, see what each does, and save them', open: () => '#/scenes', first: '#side .ffind', stops: filters, after: unfilter },
  matching: { name: 'Choosing a match', about: "What to do when Alcova isn't sure", edits: true, open: () => '#/new', first: '.newp', stops: matching, after: clear },
  moments: { name: 'Moments', about: 'Jump to a time in a video, and mark your own', first: '.marks', stops: moments, after: () => { clear(); if (tab != null) localStorage.sceneTab = tab; tab = null }, open: async () => {
    const ask = (filter: unknown) => api.post<Schemas['Page']>('/scenes/query', { filter, sort: 'created_at', desc: true, limit: 1 }).then(p => p.items[0], () => null)
    // Without any moments an example is made up on the newest scene.
    const one = await ask({ field: 'moments', op: 'gte', value: 1 }) ?? (app.me?.can_edit ? await ask(null) : null)
    // The part below the video that is shown is remembered on this device.
    if (one) { tab = localStorage.sceneTab ?? 'about'; localStorage.sceneTab = 'moments' }
    return one ? '#/scene/' + one.id : '#/moments'
  } },
  edit: { name: 'Editing a scene', about: 'Its title, date, performers and the rest', edits: true, first: '.editit', stops: editing, after: clear, open: () => newest().then(s => (s ? '#/scene/' + s.id : '#/scenes')) },
  duplicates: { name: 'Duplicates', about: 'Videos you have more than once', edits: true, open: () => '#/health/duplicates/same', first: '.dp-pick', stops: duplicates, after: clear },
  tidy: { name: 'Tidying tags', about: 'Tags that mean the same, or have no place', edits: true, open: () => '#/tags/tidy', first: '.svc1', stops: tidying, after: clear },
  work: { name: 'Background work', about: 'What the server is doing, and how much it may', runs: true, open: () => '#/settings/work', first: '#s-pause', stops: working, after: clear },
  leave: { name: 'Moving for good', about: 'When you are done with Stash. Only shown, nothing moves', runs: true, open: () => '#/settings/stash', first: '.copyHelp', stops: async () => moving, after: clear },
}
/** The lists that were closed before the example opened them. */
let opened: string[] = []
/** One's own filter comes back, and the lists are as they were. */
export function unfilter() { app.example(null); empty(); fill('#side .ffind', ''); if (seen('#side .saved form')) seen('#side .saved .toggle')?.click(); for (const n of opened) fold(n, false); opened = [] }
/** Takes out what was typed to find something. */
const empty = () => document.querySelectorAll<HTMLInputElement>('#side details input[type=search]').forEach(x => { if (x.value) { x.value = ''; x.dispatchEvent(new Event('input', { bubbles: true })) } })
/** Opens the list something is in, types its name and presses it. */
export function choosing(page: 'scenes' | 'moments', i: { kind: string; name: string }): Act[] {
  const list = i.kind === 'performers' ? 'Performers' : i.kind === 'studio' ? 'Studios' : page === 'moments' ? 'Moment tags' : 'Tags'
  const box = () => [...document.querySelectorAll<HTMLDetailsElement>('#side details.whobox')].find(d => d.querySelector('summary h4')?.textContent === list)
  return [
    { run: () => { if (!isOpen(list) && !opened.includes(list)) opened.push(list) } },
    { tap: () => (box()?.open ? null : box()?.querySelector<HTMLElement>('summary')), maybe: true },
    { tap: () => box()?.querySelector<HTMLElement>('input[type=search]'), type: i.name, maybe: true },
    { tap: () => [...(box()?.querySelectorAll<HTMLElement>('li .yes') ?? [])].find(b => b.querySelector('.what')?.textContent === i.name) },
    { run: empty },
  ]
}
/** An example is chosen step by step, from what the library has. One's own filter waits until the end. */
async function filters(): Promise<Stop[]> {
  const page = app.page === 'moments' ? 'moments' : 'scenes', it = await example(page), v = it && steps(it, app.view.sort)
  const show = (at: 'one' | 'two' | 'group' | 'or', why = false, way?: () => Act[]) => (v ? { ready: () => { empty(); app.example(v[at], why) }, way: way?.() } : {})
  const labelled = (text: string) => () => [...document.querySelectorAll<HTMLElement>('#side .addor')].find(b => b.textContent?.startsWith(text))
  const pick = (k: 'b' | 'c') => choosing(page, it![k])
  const many = (n: number) => `${num(n)} ${n === 1 ? page.slice(0, -1) : page}`
  return [
    { id: 'one', at: '#side .picked', title: v ? "Let's try one" : 'What you chose', says: v ? `This is an example, with a tag of yours. ${many(it.one)} ${it.one === 1 ? 'has' : 'have'} it. Your own filter comes back at the end.` : 'It is shown at the top. Press a choice to change it, or its cross to take it out.', ...show('one') },
    { id: 'two', at: '#side .picked', title: 'Choose more', says: v ? `The word “and” says that both have to fit. That leaves ${many(it.two)}.` : 'Everything you choose has to fit, so each choice leaves fewer.', ...show('two', false, () => pick('b')) },
    { id: 'see', at: '#side .why .venn', title: 'See how they overlap', says: '“See what each part does” draws your choices. The middle is what fits all of them.', ...show('two', true, () => [{ tap: labelled('See what each') }]) },
    { id: 'bars', at: '#side .why .wl', title: 'What each one does', says: 'The bar shows how many fit that choice alone, and the line is what fits now. Try it: untick one and see what changes.', live: !!v, ...show('two', true) },
    { id: 'group', at: v ? '#side .picked' : '#side .comb', title: 'One of them is enough', says: v ? `“${it!.b.name} or…” takes another beside it, and one of the two is enough. You can also press the word between two choices to turn it: “and” becomes “or”, and back.` : '“or…” after a choice takes another beside it, and one of the two is enough. You can also press the word between two choices to turn it.', ...show('group', false, () => [{ run: () => app.example(v!.one) }, { run: () => app.example(v!.two) }, { tap: '#side .orto' }, ...pick('c'), { tap: '#side .ging .main' }]) },
    { id: 'or', at: v ? '#side .picked' : '#side .comb', title: 'Or something else', says: '“Or a second filter…” starts one beside the first. A ' + page.slice(0, -1) + ' that fits either of them is shown.', ...show('or', false, () => [{ run: () => app.example(v!.two) }, { tap: labelled('Or a second') }, ...pick('c')]) },
    { id: 'find', at: '#side .ffind', above: true, title: 'Find any filter', says: 'Type a name, a tag, or a word such as codec. It looks through all of them at once, and shows what fits below.', ...(it ? { ready: () => { app.example(v!.one); tick().then(() => fill('#side .ffind', it.c.name)) }, way: [{ run: () => app.example(v!.one) }, { tap: '#side .ffind', type: it.c.name }] } : {}) },
    { id: 'save', at: '#side .saved', title: 'Keep the good ones', says: 'Give it a name and press Save, and it is there on all your devices.' + (v ? ' The example goes away now, and what you had is back.' : ''), ...(v ? { ready: () => { fill('#side .ffind', ''); app.example(v.two) }, way: [{ run: () => fill('#side .ffind', '') }, { tap: '#side .saved .new' }, { tap: '#side .saved form input', type: 'Friday evening' }] } : {}) },
  ]
}
/** One of one's own scenes, as if it had just come in. In a library without any details yet, the file that waits there is shown instead. */
async function matching(): Promise<Stop[]> {
  const it = await arrived()
  if (!it) return OWN_FILE
  const show = (o: Parameters<typeof it.show>[0]) => () => it.show(o), words = [it.it.title, it.it.studio?.name].filter(Boolean).join(' ')
  return [
    { id: 'file', at: '.iti-one .nrow', title: 'Say this just came in', says: 'This is an example with a video of yours. Alcova looked the file up by its content and its name, but no match was certain.', ready: show({ wrong: true }) },
    { id: 'wrong', at: '.iti .cand', title: 'Is it this one?', says: `Compare the title, the picture and the length with your file. Here the length is off by ${time(it.off)}, so it's another video.`, ready: show({ wrong: true }) },
    { id: 'match', at: '.iti .cand', title: 'Then look at the next', says: '“Show the other match” brings it up. This one fits, and the line with the name of the site says why Alcova thinks so.', ready: show({ known: true }), way: [{ tap: '.iti .iti-do .do' }] },
    { id: 'who', at: '.iti .whois', live: true, title: 'Someone you know?', says: 'The name could be someone in your library. Try it: say who it is, so nobody is in there twice.', ready: show({}) },
    { id: 'use', at: '.iti .cand>.do', live: true, title: 'This is the one', says: 'Press “Yes, use it”. Nothing in your library changes in this example.', ready: show({ known: true }), way: [{ tap: () => (seen('.iti .whois [aria-pressed=true]') ? null : seen('.iti .whois .sug button')), maybe: true }] },
    { id: 'done', at: '.newp>.strip', title: 'All filled in', says: 'The title, performers, studio and date came with one press. “Undo all” takes it back.', ready: show({ done: true }), way: [{ tap: '.iti .cand>.do' }] },
    { id: 'no', at: '.iti .lookup', live: true, title: 'And if none is right?', says: 'Search with your own words: the title, with a performer or the studio, is usually enough. A link to the scene works too. Press “Search”.', ready: () => { show({ wrong: true, own: true })(); tick().then(() => fill('.iti .lookup input', words)) }, way: [{ tap: '.newp>.strip .do' }, { run: show({ wrong: true }) }, { tap: '.iti .iti-do [aria-expanded]' }, { tap: '.iti .lookup input', type: words }] },
    { id: 'found', at: '.iti .cand', title: 'Found it', says: 'What your words led to is shown in the same way, for you to compare. If there is nothing yet, skip it and decide later.', ready: show({ known: true }), way: [{ tap: '.iti .lookup .do' }] },
  ]
}
const OWN_FILE: Stop[] = [
    { id: 'file', at: '.iti-one .nrow', title: 'This is your file', says: 'Alcova looked it up by its content and its name, but no match was certain.' },
    { id: 'match', at: '.iti .cand', title: 'This may be it', says: 'Compare the picture, the title and the length with your file. The line below them says why Alcova thinks so.' },
    { id: 'who', at: '.iti .whois', title: 'Do you know them already?', says: 'The name could be someone in your library. Say who it is first, so nobody is in there twice.' },
    { id: 'use', at: '.iti .cand>.do', title: "If it's the one", says: 'This fills in the title, performers and the rest. Undo takes it all back.' },
    { id: 'no', at: '.iti .iti-do', title: "If it isn't", says: 'Look at the other matches if there are any, or search with your own words or a link to the scene. Skip it if you want to decide later.' },
  ]
async function moments(): Promise<Stop[]> {
  const s = app.page === 'scene' ? await api.get<Schemas['Scene']>('/scenes/' + app.path[1]).catch(() => null) : null, tags = s && app.me?.can_edit ? (await loadTags().catch(() => null))?.tags ?? [] : [], most = (l: typeof tags) => l.toSorted((a, b) => b.moments - a.moments || b.total - a.total)[0]
  // A tag the scene has, for a moment that could be real.
  const fresh = tags.filter(t => !s?.moments_list.some(m => m.title === t.name)), tag = most(fresh.filter(t => s?.tags.some(x => x.id === t.id))) ?? most(fresh), it = s && marks(s.moments_list, s.duration ?? 60, tag?.name), own = !!s?.moments_list.length
  let when = Math.round((s?.duration ?? 60) * .45)
  const show = (more = false, ...way: Act[]) => (it ? { ready: () => { when = demo.adding?.at ?? when; demo.adding = null; demo.moments = more ? it.more(when) : it.some }, way: way.length ? way : undefined } : {})
  return [
    { id: 'jump', at: '.marks .mk', live: !!it, title: 'A moment is a time with a name', says: (own || !it ? '' : 'These two are examples. ') + 'Try it: press one, and the video jumps there.', ...show() },
    { id: 'line', at: '.player .line', title: 'On the timeline too', says: 'Each moment has a mark here, so you see where things are.', ...show(false, { tap: '.marks .mkgo' }) },
    ...(app.me?.can_edit ? [
      { id: 'add', at: '.marks .mtop .do', live: !!it, title: 'Add your own', says: 'Play or drag to the right time, then press this.' + (it ? ' Try it now.' : ' Choose a tag there, and save it.'), ...show() },
      ...(it ? [
        { id: 'fill', at: '.medit .tpick', live: true, title: 'Say what it is', says: 'Type a few letters of a tag, and choose it from the list. The moment starts where the video was, and you can move that or give it an end below.', ready: () => { demo.adding ??= { at: when, tag: null } }, way: [{ tap: '.marks .mtop .do' }] },
        { id: 'save', at: '.medit .efoot .main', live: true, title: 'And save it', says: 'The tag is its name, unless you give it a title of its own. Press “Save”. In this example nothing is kept.', ready: () => { demo.adding = { at: demo.adding?.at ?? when, tag: tag?.id ?? null } }, way: tag ? [{ tap: () => (seen('.medit .ec') ? null : seen('.medit .tpick input')), type: tag.name, maybe: true }, { tap: '.medit .tpick .sug button', maybe: true }] : undefined },
      ] satisfies Stop[] : []),
      { id: 'added', at: '.marks .example', title: 'There it is', says: 'It has a place on the timeline as well. Alcova makes its picture by itself.', ...show(true, { tap: '.medit .efoot .main' }) },
      { id: 'edit', at: '.marks .example .mkedit:last-child', title: 'Not quite right?', says: 'The pen changes its time, its end or its tag, or removes it.' + (it ? ' This example goes away now.' : ''), ...show(true) },
    ] : []),
  ]
}
/** One of one's own scenes, as if a smaller copy of it had turned up, until that copy is gone. */
async function duplicates(): Promise<Stop[]> {
  const it = await twice(!!app.me?.administrator), tab = (name: string) => () => [...document.querySelectorAll<HTMLElement>('.dp-pick button')].find(b => b.textContent?.startsWith(name))
  const show = (o: Parameters<NonNullable<typeof it>['show']> = [], ...way: Act[]) => (it ? { ready: () => it.show(...o), way: way.length ? way : undefined } : {})
  return [
    { id: 'group', at: '.dp-group .dp-list', title: 'One video, two files', says: (it ? 'This is an example: a video of yours, and a smaller copy that we made up. ' : '') + 'Files that belong together are shown side by side.', ...show() },
    { id: 'keep', at: '.dp-file.keep', title: 'The one to keep', says: 'Alcova suggests the best one, and says why.', ...show() },
    { id: 'leave', at: '.dp-group .dp-top .do', title: 'Not the same after all?', says: 'This takes them off the list, and both stay as they are. The bottom of the page brings them back.', ...show() },
    { id: 'merge', at: '.dp-one .do', live: !!it, title: 'Make them one scene', says: 'It gets the tags, performers, moments and plays of both.' + (it ? ' Try it: nothing in your library changes.' : ''), ...show() },
    ...(it?.trash ? [{ id: 'done', at: '.dp-one .do', live: true, title: 'One scene now', says: `It plays the better file, and still has the other. If you don't need that one, press “Move the other file to the trash”.${it.trash === 'off' ? ' For your own files, turn the trash on first, in Settings under Folders and files.' : ''}`, ...show(['one', 'alike', { said: true }], { tap: '.dp-one .do' }) } satisfies Stop]
      : [{ id: 'done', at: '.dp-group .dp-list', title: 'One scene now', says: 'It still has both files, and plays the better one. “Undo” makes them two again.', ...show(['one', 'alike', { said: true }], { tap: '.dp-one .do' }) } satisfies Stop]),
    ...(it ? [
      ...(it.trash ? [] : [{ id: 'go', at: '.dp-can li', title: "The one you don't need", says: '“Can go” lists every file that has a better one beside it. An administrator can move them to the trash from here.', ...show(['one', 'extra'], { tap: '.dp-one .do' }) }]),
      ...(it.trash ? [
        { id: 'trash', at: '.dp-can li', title: 'It waits in the trash', says: 'Nothing is deleted yet, and it still takes up space. “Put back” returns it to where it was.', ...show(['trash', 'trash'], { tap: '.dp-one .do' }, { run: () => it.show('trash', 'alike', { said: true }) }, { tap: '.dp-said .see1' }) },
        { id: 'empty', at: '.dp-group .dp-acts', title: 'Gone for good', says: 'Emptying the trash deletes the files from the disk and frees the space. It asks first, as there is no undo for that.', ...show(['trash', 'trash', { emptying: true }], { tap: '.dp-group .dp-acts .do' }) },
      ] : []),
    ] satisfies Stop[] : []),
    { id: 'kinds', at: '.dp-pick', title: 'More than one kind', says: 'The same file twice, videos that look alike, and ones that were cut or are longer. “Can go” lists every file you no longer need, from all of them.' + (it ? ' The example goes away now.' : ''), ...show(it ? [it.trash ? 'trash' : 'one', 'alike'] : [], { tap: tab('Look alike') }) },
  ]
}
const newest = () => api.post<Schemas['Page']>('/scenes/query', { filter: null, sort: 'created_at', desc: true, limit: 30 }).then(p => p.items[0], () => null)
/** One of one's own scenes in its real window. What is typed there goes away. */
async function editing(): Promise<Stop[]> {
  const id = +app.path[1], [s, some] = await Promise.all([api.get<Schemas['Scene']>('/scenes/' + id).catch(() => null), api.post<Schemas['Page']>('/scenes/query', { filter: null, sort: 'created_at', desc: true, limit: 40 }).then(p => p.items, () => [])])
  const who = some.flatMap(c => c.performers).find(p => !s?.cast.some(c => c.id === p.id)), TITLE = 'A walk by the sea', DAY = '2024-06-15'
  // Everything up to this one is filled in, also when nothing was pressed on the way there.
  const show = (open: boolean, n = 0, title = '') => () => { demo.edit = { open, who: n > 2 && who ? { id: who.id, name: who.name } as Schemas['Hit'] : null, title }; tick().then(() => { if (n > 0) fill('#e-title', TITLE); if (n > 1) fill('#e-date', DAY); if (n > 2) fill('#e-performers', '') }) }
  const type = (tap: string, type: string): Act => ({ tap, type })
  return [
    { id: 'open', at: '.editit', live: true, title: 'Change what it says', says: 'Everything about a scene can be filled in or corrected here. Press “Edit”. This is only an example, so nothing is kept.', ready: show(false) },
    { id: 'title', at: '.ef:has(#e-title)', title: 'Its title', says: 'Type what it should be called. Until a scene has a title, the name of its file is shown.', ready: show(true, 1), way: [{ tap: '.editit' }, type('#e-title', TITLE)] },
    { id: 'date', at: '.ef:has(#e-date)', title: 'When it came out', says: 'The year first, then the month and the day. Only the year is fine too.', ready: show(true, 2), way: [type('#e-date', DAY)] },
    { id: 'who', at: '.ef:has(#e-performers)', title: 'Who is in it', says: `Type a few letters and choose from the list.${who ? ` Here it is ${who.name}.` : ''} “Add … as new” is for someone your library doesn’t have. The studio and the tags work the same way.`, ready: show(true, 3), way: who ? [type('#e-performers', who.name), { tap: '.ef:has(#e-performers) .sug button' }] : undefined },
    ...(s && s.services.length + s.unknown_to.length ? [{ id: 'look', at: '#edit .lookup', title: 'Or let it be filled in', says: '“Find details” asks StashDB and the like. What it finds fills only what is empty, and you see it before you save.', ready: show(true, 3) }] : []),
    { id: 'save', at: '#edit .efoot .main', live: true, title: 'Then save', says: 'Nothing changes before you press “Save”. Your video file stays as it is.', ready: show(true, 3) },
    { id: 'done', at: '.rrow .strip', title: 'Saved', says: '“Undo” takes it back, now or later under Changes in the Library. The example goes away now.', ready: show(false, 0, TITLE), way: [{ tap: '#edit .efoot .main' }] },
  ]
}
/** Tags of one's own beside made-up ones that mean the same. */
async function tidying(): Promise<Stop[]> {
  const it = twins((await loadTags().catch(() => null))?.tags ?? []), show = (o: Parameters<typeof it.show>[0] = {}, ...way: Act[]) => ({ ready: () => it.show(o), way: way.length ? way : undefined }), SAME = '.tidy1[aria-label="These look like one tag"]', LOOSE = '.tidy1[aria-label="Not in the tree"]'
  const box = (n: number) => () => document.querySelectorAll<HTMLElement>(`${SAME} .tidyrow input`)[n]
  return [
    { id: 'pair', at: '.tidyrow', title: 'Two that mean the same', says: `This is an example: “${it.a.name}”, and a second one we made up. The numbers are how many scenes have each. Press a number to open that tag.`, ...show() },
    { id: 'keep', at: '.tidyrow', live: true, title: 'This one stays', says: 'The marked one is kept. If you would rather keep the other, press that one instead.', ...show() },
    { id: 'merge', at: '.tidyrow .do', live: true, title: 'Make them one', says: 'Press “Merge”. Nothing in your library changes in this example.', ...show() },
    { id: 'go', at: '.tact .efoot .main', live: true, title: 'And merge', says: 'Scenes, moments and performers of the other go to the one that stays, and its name still finds it. This is the press that does it.', ...show({ merging: true }, { tap: '.tidyrow .do' }) },
    { id: 'done', at: '.strip[role=status]', title: 'One tag now', says: '“Undo” makes them two again. Later you find it under Changes in the Library.', ...show({ merged: true }, { tap: '.tact .efoot .main' }) },
    { id: 'many', at: SAME, title: 'Several at once', says: 'Tick the ones you are sure of, and one press merges them all, each into the tag that is marked.', ...show({ sel: { same: [0, 1] } }, { tap: '.strip[role=status] button.do' }, { run: () => it.show() }, { tap: box(0) }, { tap: box(1) }) },
    { id: 'rest', at: LOOSE, title: 'Tags without a place', says: 'It also finds tags that nothing is above or below, that have no category, or that are used only once. Choose some, and what you can do with them appears.', ...show({ sel: { loose: [it.first] } }, { run: () => it.show() }, { tap: LOOSE + ' .pchips button' }) },
  ]
}
/** Work that goes on while one looks. */
async function working(): Promise<Stop[]> {
  const it = await busy(tried), show = (o: Parameters<typeof it.show>[0] = {}, ...way: Act[]) => ({ ready: () => it.show(o), way: way.length ? way : undefined })
  return [
    { id: 'now', at: '.batch', title: 'What it is doing now', says: 'This is an example. New files are read and get their pictures here, one after the other, while you do something else. The bar shows how far it is.', ...show() },
    { id: 'pause', at: '#s-pause .flip', live: true, title: 'Need the computer?', says: 'Press “Pause”. What is being done is finished first.', ...show() },
    { id: 'waits', at: '.batch', title: 'Now it waits', says: 'Nothing is lost: it goes on where it was once you turn Pause off.', ...show({ stopped: true }, { tap: '#s-pause .flip' }) },
    { id: 'failed', at: '#s-failed', live: true, title: 'When something fails', says: '“Show which” says what it was and why. Press “Try again” once that is put right, or “Forget them”.', ready: () => { it.show(); tick().then(() => { const d = document.querySelector<HTMLDetailsElement>('#s-failed details'); if (d) d.open = true }) }, way: [{ tap: '#s-pause .flip' }, { tap: '#s-failed summary' }] },
    { id: 'recent', at: '.done1', title: 'What it did', says: 'The last ones that were finished, and how long each took. “The whole log” has the rest.', ...show({ failed: false }, { tap: '#s-failed .buttons .do' }) },
    { id: 'power', at: '#s-power', live: true, title: 'How hard it works', says: '“Gently” keeps the computer quiet, and “Fully” is done soonest. Playing a video always comes first. Try them.', ...show({ failed: false }) },
    { id: 'night', at: '#s-night', title: 'Or only at night', says: 'Then pictures are made between 1 and 7 o’clock. The example goes away now, and your own settings are as they were.', ...show({ failed: false, set: { night_only: true } }, { tap: '#s-night .flip' }) },
  ]
}
/** Only shown: nothing there can be pressed, and the button that moves is never pressed for anyone. */
const moving: Stop[] = [
  { id: 'what', at: '#s-leave', title: 'When you are done with Stash', says: 'This is an example, and nothing is moved. Moving for good ends the connection, so Alcova needs nothing from Stash any more. Stash itself stays as it is.', ready: () => leaving('before') },
  { id: 'look', at: '#s-leave .dry', title: 'First, what it does', says: '“See what it does” only looks. It says what comes along and how much room that takes.', ready: () => leaving('look'), way: [{ tap: '#s-leave .buttons .do', show: true }] },
  { id: 'clips', at: '#s-leave .clips1', title: 'Clips of moments', says: 'Alcova can make new ones, which are smaller, or copy the ones Stash made.', ready: () => leaving('look') },
  { id: 'go', at: '#s-leave .dry .buttons', title: 'Only this starts it', says: 'Changed something in Stash lately? “Sync once more” first. Then “Move for good” starts it. We don’t press it here.', ready: () => leaving('look') },
  { id: 'moves', at: '.batch', title: 'While it moves', says: 'It can take a while. You can leave the page, or press “Stop”, and you are still connected.', ready: () => leaving('moves') },
  { id: 'done', at: '.set1:has(.complete)', title: 'And then it is done', says: 'Alcova has everything itself, and has forgotten the key. You can connect the same Stash again if you change your mind.', ready: () => leaving('done') },
]
