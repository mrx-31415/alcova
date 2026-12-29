import { api, type Schemas } from './api'
import { example, steps } from './example'
import { num } from './format'
import { app } from './state.svelte'
/** One thing that is lit, with what is said about it. */
export type Stop = { id: string; /** What it points at, the first of these that shows */ at: string; title: string; says: string; /** What is lit can be tried */ live?: boolean; /** Gets the page ready for it */ ready?: () => void }
export type Help = 'matching' | 'filters' | 'moments' | 'duplicates'
type Page = { name: string; about: string; /** Only for those who may edit */ edits?: boolean; /** Where it can be shown. Things there may still be missing */ open: () => string | Promise<string>; /** What has to be there first */ first: string; stops: Stop[] | (() => Promise<Stop[]>); /** Puts back what the stops changed */ after?: () => void }
/** Help with single pages. Each points at the real things there, and says no more than one needs to begin. */
export const GUIDES: Record<Help, Page> = {
  filters: { name: 'Filters', about: 'Combine choices, see what each does, and save them', open: () => '#/scenes', first: '#side .ffind', stops: filters, after: () => app.example(null) },
  matching: { name: 'Choosing a match', about: "What to do when Alcova isn't sure", edits: true, open: () => '#/new', first: '.iti .cand', stops: [
    { id: 'file', at: '.iti-one .nrow', title: 'This is your file', says: 'Alcova looked it up by its content and its name, but no match was certain.' },
    { id: 'match', at: '.iti .cand', title: 'This may be it', says: 'Compare the picture, the title and the length with your file. The line below them says why Alcova thinks so.' },
    { id: 'who', at: '.iti .whois', title: 'Do you know them already?', says: 'The name could be someone in your library. Say who it is first, so nobody is in there twice.' },
    { id: 'use', at: '.iti .cand>.do', title: "If it's the one", says: 'This fills in the title, performers and the rest. Undo takes it all back.' },
    { id: 'no', at: '.iti .iti-do', title: "If it isn't", says: 'Look at the other matches if there are any, or search with your own words or a link to the scene. Skip it if you want to decide later.' },
  ] },
  moments: { name: 'Moments', about: 'Jump to a time in a video, and mark your own', first: '.marks .mk,.marks .hint2', open: async () => {
    const one = await api.post<Schemas['Page']>('/scenes/query', { filter: { field: 'moments', op: 'gte', value: 1 }, sort: 'created_at', desc: true, limit: 1 }).catch(() => null)
    // The part below the video that is shown is remembered on this device.
    if (one?.items.length) localStorage.sceneTab = 'moments'
    return one?.items.length ? '#/scene/' + one.items[0].id : '#/moments'
  }, stops: [
    { id: 'moment', at: '.marks .mk', title: 'This is a moment', says: 'A time in the video with a name. Press it to jump there.' },
    { id: 'line', at: '.player .line', title: 'On the timeline too', says: 'Each moment has a mark here, so you see where things are.' },
    { id: 'add', at: '.marks .mtop .do', title: 'Add your own', says: 'Play or drag to the right time first, then press this and choose a tag.' },
    { id: 'edit', at: '.marks .mkedit', title: 'Not quite right?', says: 'Change its time, its end or its tag, or remove it.' },
  ] },
  duplicates: { name: 'Duplicates', about: 'Videos you have more than once', edits: true, open: () => '#/health/duplicates/same', first: '.dp-group,.dp-none', stops: [
    { id: 'kinds', at: '.dp-pick', title: 'Several kinds', says: 'The same file twice, videos that look alike, and ones that were cut or are longer. The number is how many there are.' },
    { id: 'group', at: '.dp-group .dp-top', title: 'One video, more than one file', says: 'They are shown together, with how much room keeping only one would free.' },
    { id: 'keep', at: '.dp-file.keep', title: 'The one to keep', says: 'Alcova suggests the best one, and says why.' },
    { id: 'merge', at: '.dp-one .do', title: 'Make them one scene', says: 'It gets the tags, performers, moments and plays of all of them. No file is deleted by this.' },
    { id: 'leave', at: '.dp-group .dp-top .do', title: 'Want to keep them all?', says: 'This takes them off the list. The bottom of the page brings them back.' },
  ] },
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
