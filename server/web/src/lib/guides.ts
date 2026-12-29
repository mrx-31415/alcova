import { api, type Schemas } from './api'
import { clear, demo, duplicates as twice, matching as arrived, moments as marks } from './demo.svelte'
import { example, steps } from './example'
import { num, time } from './format'
import { app } from './state.svelte'
/** One thing that is lit, with what is said about it. */
export type Stop = { id: string; /** What it points at, the first of these that shows */ at: string; title: string; says: string; /** What is lit can be tried */ live?: boolean; /** Gets the page ready for it */ ready?: () => void }
export type Help = 'matching' | 'filters' | 'moments' | 'duplicates'
type Page = { name: string; about: string; /** Only for those who may edit */ edits?: boolean; /** Where it can be shown. Things there may still be missing */ open: () => string | Promise<string>; /** What has to be there first */ first: string; stops: Stop[] | (() => Promise<Stop[]>); /** Puts back what the stops changed */ after?: () => void }
/** The part of a scene's page that was open before. */
let tab: string | null = null
/** Help with single pages. Each points at the real things there, and says no more than one needs to begin. */
export const GUIDES: Record<Help, Page> = {
  filters: { name: 'Filters', about: 'Combine choices, see what each does, and save them', open: () => '#/scenes', first: '#side .ffind', stops: filters, after: () => app.example(null) },
  matching: { name: 'Choosing a match', about: "What to do when Alcova isn't sure", edits: true, open: () => '#/new', first: '.newp', stops: matching, after: clear },
  moments: { name: 'Moments', about: 'Jump to a time in a video, and mark your own', first: '.marks', stops: moments, after: () => { clear(); if (tab != null) localStorage.sceneTab = tab; tab = null }, open: async () => {
    const ask = (filter: unknown) => api.post<Schemas['Page']>('/scenes/query', { filter, sort: 'created_at', desc: true, limit: 1 }).then(p => p.items[0], () => null)
    // Without any moments an example is made up on the newest scene.
    const one = await ask({ field: 'moments', op: 'gte', value: 1 }) ?? (app.me?.can_edit ? await ask(null) : null)
    // The part below the video that is shown is remembered on this device.
    if (one) { tab = localStorage.sceneTab ?? 'about'; localStorage.sceneTab = 'moments' }
    return one ? '#/scene/' + one.id : '#/moments'
  } },
  duplicates: { name: 'Duplicates', about: 'Videos you have more than once', edits: true, open: () => '#/health/duplicates/same', first: '.dp-pick', stops: duplicates, after: clear },
}
/** An example is chosen step by step, from what the library has. One's own filter waits until the end. */
async function filters(): Promise<Stop[]> {
  const page = app.page === 'moments' ? 'moments' : 'scenes', it = await example(page), v = it && steps(it, app.view.sort)
  const show = (at: 'one' | 'two' | 'group' | 'or', why = false) => (v ? { ready: () => app.example(v[at], why) } : {})
  const many = (n: number) => `${num(n)} ${n === 1 ? page.slice(0, -1) : page}`
  return [
    { id: 'one', at: '#side .picked', title: v ? "Let's try one" : 'What you chose', says: v ? `This is an example, with a tag of yours. ${many(it.one)} ${it.one === 1 ? 'has' : 'have'} it. Your own filter comes back at the end.` : 'It is shown at the top. Press a choice to change it, or its cross to take it out.', ...show('one') },
    { id: 'two', at: '#side .picked', title: 'Choose more: and', says: v ? `Now both have to fit. That leaves ${many(it.two)}.` : 'Everything you choose has to fit, so each choice leaves fewer.', ...show('two') },
    { id: 'see', at: '#side .why .venn', title: 'See how they overlap', says: '“See what each part does” draws your choices. The middle is what fits all of them.', ...show('two', true) },
    { id: 'bars', at: '#side .why .wl', title: 'What each one does', says: 'The bar shows how many fit that choice alone, and the line is what fits now. Try it: untick one and see what changes.', live: !!v, ...show('two', true) },
    { id: 'group', at: v ? '#side .picked' : '#side .comb', title: 'A group: any of these', says: '“Add a group…” makes one. The group has to fit as well as the rest, but one choice inside it is enough. Switch it to “All of” if you need them all, or to “Not” to leave them out.', ...show('group') },
    { id: 'or', at: v ? '#side .picked' : '#side .comb', title: 'Something else: or', says: '“Or something else…” starts a second filter beside the first. A ' + page.slice(0, -1) + ' that fits either of them is shown.', ...show('or') },
    { id: 'find', at: '#side .ffind', title: 'Find any filter', says: 'Type a name, a tag, or a word such as codec. It looks through all of them at once.', ...show('two') },
    { id: 'save', at: '#side .saved', title: 'Keep the good ones', says: 'Save a filter under a name, and it is there on all your devices.' + (v ? ' The example goes away now, and what you had is back.' : ''), ...show('two') },
  ]
}
/** One of one's own scenes, as if it had just come in. In a library without any details yet, the file that waits there is shown instead. */
async function matching(): Promise<Stop[]> {
  const it = await arrived()
  if (!it) return OWN_FILE
  const show = (o: Parameters<typeof it.show>[0]) => () => it.show(o)
  return [
    { id: 'file', at: '.iti-one .nrow', title: 'Say this just came in', says: 'This is an example with a video of yours. Alcova looked the file up by its content and its name, but no match was certain.', ready: show({ wrong: true }) },
    { id: 'wrong', at: '.iti .cand', title: 'Is it this one?', says: `Compare the title, the picture and the length with your file. Here the length is off by ${time(it.off)}, so it's another video.`, ready: show({ wrong: true }) },
    { id: 'match', at: '.iti .cand', title: 'Then look at the next', says: '“Show the other match” brings it up. This one fits, and the line with the name of the site says why Alcova thinks so.', ready: show({ known: true }) },
    { id: 'who', at: '.iti .whois', live: true, title: 'Someone you know?', says: 'The name could be someone in your library. Try it: say who it is, so nobody is in there twice.', ready: show({}) },
    { id: 'use', at: '.iti .cand>.do', live: true, title: 'This is the one', says: 'Press “Yes, use it”. Nothing in your library changes in this example.', ready: show({ known: true }) },
    { id: 'done', at: '.newp>.strip', title: 'All filled in', says: 'The title, performers, studio and date came with one press. “Undo all” takes it back.', ready: show({ done: true }) },
    { id: 'no', at: '.iti .lookup', title: 'And if none is right?', says: 'Search with your own words, or paste a link to the scene. You can also skip it and decide later.', ready: show({ own: true, known: true }) },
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
  const s = app.page === 'scene' ? await api.get<Schemas['Scene']>('/scenes/' + app.path[1]).catch(() => null) : null, it = s && marks(s.moments_list, s.duration ?? 60), own = !!s?.moments_list.length
  const show = (more = false) => (it ? { ready: () => { demo.moments = more ? it.more : it.some } } : {})
  return [
    { id: 'jump', at: '.marks .mk', live: !!it, title: 'A moment is a time with a name', says: (own || !it ? '' : 'These two are examples. ') + 'Try it: press one, and the video jumps there.', ...show() },
    { id: 'line', at: '.player .line', title: 'On the timeline too', says: 'Each moment has a mark here, so you see where things are.', ...show() },
    ...(app.me?.can_edit ? [
      { id: 'add', at: '.marks .mtop .do', live: !!it, title: 'Add your own', says: 'Play or drag to the right time, then press this and choose a tag.' + (it ? ' Press it now to see what you get.' : ''), ...show() },
      { id: 'added', at: '.marks .example', title: 'There it is', says: 'It has a place on the timeline as well. Alcova makes its picture by itself.', ...show(true) },
      { id: 'edit', at: '.marks .example .mkedit', title: 'Not quite right?', says: 'The pen changes its time, its end or its tag, or removes it.' + (it ? ' This example goes away now.' : ''), ...show(true) },
    ] : []),
  ]
}
/** One of one's own scenes, as if a smaller copy of it had turned up. */
async function duplicates(): Promise<Stop[]> {
  const it = await twice(), show = (done = false) => (it ? { ready: () => it.show({ done }) } : {})
  return [
    { id: 'group', at: '.dp-group .dp-list', title: 'One video, two files', says: (it ? 'This is an example: a video of yours, and a smaller copy that we made up. ' : '') + 'Files that belong together are shown side by side.', ...show() },
    { id: 'keep', at: '.dp-file.keep', title: 'The one to keep', says: 'Alcova suggests the best one, and says why.', ...show() },
    { id: 'merge', at: '.dp-one .do', live: !!it, title: 'Make them one scene', says: 'It gets the tags, performers, moments and plays of both.' + (it ? ' Try it: nothing in your library changes.' : ''), ...show() },
    { id: 'done', at: '.strip[role=status]', title: 'One scene now', says: 'No file was deleted by that, and “Undo” makes them two again.', ...show(true) },
    { id: 'leave', at: '.dp-group .dp-top .do', title: 'Not the same after all?', says: 'This takes them off the list. The bottom of the page brings them back.', ...show() },
    { id: 'kinds', at: '.dp-pick', title: 'More than one kind', says: 'The same file twice, videos that look alike, and ones that were cut or are longer. “Can go” lists the files you no longer need.', ...show() },
  ]
}
