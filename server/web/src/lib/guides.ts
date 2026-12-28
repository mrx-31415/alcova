import { api, type Schemas } from './api'
/** One thing that is lit, with what is said about it. */
export type Stop = { id: string; /** What it points at, the first of these that shows */ at: string; title: string; says: string; /** What is lit can be tried */ live?: boolean }
export type Help = 'matching' | 'filters' | 'moments' | 'duplicates'
type Page = { name: string; about: string; /** Only for those who may edit */ edits?: boolean; /** Where it can be shown. Things there may still be missing */ open: () => string | Promise<string>; /** What has to be there first */ first: string; stops: Stop[] }
/** Help with single pages. Each points at the real things there, and says no more than one needs to begin. */
export const GUIDES: Record<Help, Page> = {
  filters: { name: 'Filters', about: 'Choose, combine and save them', open: () => '#/scenes', first: '#side .ffind', stops: [
    { id: 'chosen', at: '#side .picked', title: 'What you chose', says: 'A scene has to fit all of it. Press a choice to change it, or its cross to take it out.' },
    { id: 'more', at: '#side .whobox', title: 'Pick as many as you like', says: 'The numbers show how many scenes each choice leaves.' },
    { id: 'find', at: '#side .ffind', title: 'Find any filter', says: 'Type a name, a tag, or a word such as codec. It looks through all of them at once.' },
    { id: 'or', at: '#side .comb', title: 'When all of it is too strict', says: 'Start a second set of choices, and a scene only has to fit one of the two. A group can ask for any of its choices, or for none.' },
    { id: 'save', at: '#side .saved', title: 'Use it again', says: 'Save what you chose under a name. It is there on all your devices.' },
  ] },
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
