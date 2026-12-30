import { api, type Schemas } from './api'

type Value = string | number | { found: string }
type Entry = { label: string; value: Value; group?: string; /** Of the original picture */ size?: string }
export type Field = { key: string; label: string; ours: string[]; theirs: (Entry & { checked: boolean })[]; keep?: Value[]; picture?: boolean; mergeInto?: number }
export type DetailMatch = { id: number; title: string; byline: string; picture?: string; /** Of one's own file and of theirs */ lengths?: [number | null | undefined, number | null | undefined]; compare: () => Promise<Field[]> }

const normal = (s: string | number) => String(s).trim().replace(/\s+/g, ' ').toLowerCase()
export const sceneTitle = (s: Schemas['Scene']) => s.title === s.file?.path.split('/').pop()?.replace(/\.\w{2,4}$/, '') ? '' : s.title
export const sceneTexts = (m: Schemas['Candidate']) => ({ title: m.title, date: m.date, code: m.more.code, director: m.more.director, details: m.more.details })
export const personFields = {
  disambiguation: 'To tell apart', gender: 'Gender', birthdate: 'Born', death_date: 'Died', country: 'Country', ethnicity: 'Ethnicity',
  career_start: 'Active from', career_end: 'Active until', hair_color: 'Hair', eye_color: 'Eyes', height_cm: 'Height',
  measurements: 'Measurements', breast_type: 'Breasts', tattoos: 'Tattoos', piercings: 'Piercings',
} as const

export const lookScene = (id: number, words?: string) => api.post<Schemas['Looked']>(`/scenes/${id}/look-up`, { apply: false, ...(words ? { words } : {}) })
export const lookPerson = (id: number, words?: string) => api.post<Schemas['PersonMatch'][]>(`/performers/${id}/look-up`, words ? { words } : {})
const matchPicture = (id: number, image?: string) => `/api/v1/matches/${id}/picture${image ? `?image=${image}` : ''}`

export function compareText(key: string, label: string, ours?: string | number | null, theirs?: string | number | null): Field[] {
  const here = ours == null ? '' : normal(ours)
  if (theirs == null || !normal(theirs) || here === normal(theirs)) return []
  return [{ key, label, ours: here ? [String(ours)] : [], theirs: [{ label: String(theirs), value: typeof theirs === 'string' ? theirs.trim() : theirs, checked: !here }] }]
}

const entry = (label: string, value: Value = label): Entry => ({ label, value })
const ref = (r: { id: number; name: string }) => entry(r.name, r.id)
const remote = (r: { id: string; name: string }) => entry(r.name, { found: r.id })
const sameEntry = (a: Entry, b: Entry) =>
  JSON.stringify(a.value) === JSON.stringify(b.value) ||
  (!(typeof a.value === 'number' && typeof b.value === 'number') && normal(a.label) === normal(b.label))

export function compareList(key: string, label: string, ours: Entry[], offered: Entry[], also: Entry[] = []): Field[] {
  const seen = [...ours, ...also]
  const theirs: Field['theirs'] = []
  for (const x of offered) {
    if (!normal(x.label) || seen.some(y => sameEntry(x, y))) continue
    seen.push(x)
    theirs.push({ ...x, checked: !ours.length && !x.group })
  }
  return theirs.length ? [{ key, label, ours: ours.map(x => x.label), theirs, keep: ours.map(x => x.value) }] : []
}

/** Something there is one of, such as the studio of a scene. */
export function compareOne(key: string, label: string, ours: Entry | null, offered: Entry | null): Field[] {
  if (!offered || !normal(offered.label) || (ours && sameEntry(ours, offered))) return []
  return [{ key, label, ours: ours ? [ours.label] : [], theirs: [{ ...offered, checked: !ours }] }]
}

function comparePicture(key: string, label: string, ours: string | null | undefined, m: { id: number; has_picture: boolean; pictures: Schemas['MatchPicture'][] }): Field[] {
  // One of them can be taken, so they are one group.
  const all = m.pictures.map(p => ({ label: matchPicture(m.id, p.id), value: p.id, group: 'picture', size: p.width && p.height ? `${p.width} × ${p.height} px` : undefined, checked: false }))
  return m.has_picture ? [{ key, label, ours: ours ? [`/api/v1/pictures/${ours}`] : [], picture: true,
    theirs: all.length ? all : [{ label: matchPicture(m.id), value: '', checked: false }] }] : []
}

export function matchChanges(fields: Field[], picked: boolean[][]): Record<string, Value | Value[] | boolean> {
  const body: Record<string, Value | Value[] | boolean> = {}
  fields.forEach((f, i) => {
    const values = f.theirs.filter((_, j) => picked[i][j]).map(x => x.value)
    if (values.length) {
      if (f.picture && values[0]) body.match_picture = values[0]
      body[f.key] = f.picture ? true : f.keep ? [...f.keep, ...values] : values[0]
      if (f.mergeInto) body.merge_into = f.mergeInto
    }
  })
  return body
}

export function sceneDetails(s: Schemas['Scene'], m: Schemas['Candidate']): Field[] {
  const t = sceneTexts(m), studio = m.more.studio
  const people = m.performers.flatMap(p => {
    if (p.state === 'left') return []
    if (p.state === 'here' && p.here[0]) return [ref(p.here[0])]
    if (p.state !== 'unclear') return [remote(p)]
    return [...p.here.map(h => ({ ...ref(h), group: p.id })), { ...remote(p), label: `Add ${p.name} as new`, group: p.id }]
  })
  return [
    ...compareText('title', 'Title', sceneTitle(s), t.title),
    ...compareText('date', 'Released', s.date, t.date),
    ...compareOne('studio', 'Studio', s.studio ? ref(s.studio) : null, studio ? (studio.here ? ref(studio.here) : remote(studio)) : null),
    ...compareText('details', 'About', s.details, t.details),
    ...compareText('code', 'Code', s.code, t.code),
    ...compareText('director', 'Director', s.director, t.director),
    ...compareList('performers', 'Performers', s.cast.map(ref), people),
    ...compareList('tags', 'Tags', s.tags.map(ref), m.more.tags.map(t => t.here ? ref(t.here) : remote(t))),
    ...compareList('links', 'Links', s.links.map(x => entry(x)), m.more.links.map(x => entry(x))),
    ...comparePicture('cover_from_match', 'Cover', s.cover, m),
  ]
}

export function personDetails(p: Schemas['Performer'], m: Schemas['PersonMatch']): Field[] {
  const t = m.found
  return [
    ...(Object.keys(personFields) as (keyof typeof personFields)[]).flatMap(k => compareText(k, personFields[k], p[k], t[k])),
    ...compareList('aliases', 'Other names', p.aliases.map(x => entry(x)), [t.name, ...t.aliases].map(x => entry(x)), [entry(p.name)]),
    ...compareList('links', 'Links', p.links.map(x => entry(x)), t.links.map(x => entry(x))),
    ...comparePicture('photo_from_match', 'Photo', p.picture, m),
  ]
}

export async function sceneMatches(id: number, words: string, length?: number | null): Promise<DetailMatch[]> {
  const found = await lookScene(id, words)
  return found.matches.map(m => ({
    id: m.id, title: m.title || 'Untitled', byline: [m.service, m.date, m.why].filter(Boolean).join(' · '), lengths: [length, m.duration],
    picture: m.has_picture ? matchPicture(m.id) : undefined,
    compare: async () => sceneDetails(await api.get<Schemas['Scene']>(`/scenes/${id}`), m),
  }))
}

export async function personMatches(id: number, words: string): Promise<DetailMatch[]> {
  const found = await lookPerson(id, words)
  return found.map(m => ({
    id: m.id, title: m.found.name, byline: [m.service_name, m.found.disambiguation, m.found.birthdate, m.found.country].filter(Boolean).join(' · '),
    picture: m.has_picture ? matchPicture(m.id) : undefined,
    compare: async () => personDetails(await api.get<Schemas['Performer']>(`/performers/${id}`), m),
  }))
}

export async function tagMatches(id: number, words: string): Promise<DetailMatch[]> {
  const found = await api.post<Schemas['TagMatch'][]>(`/tags/${id}/look-up`, words ? { words } : {})
  const tagNameKey = (name: string) => name.replace(/[A-Z]/g, c => c.toLowerCase()) // SQLite's NOCASE only folds ASCII.
  return found.map((m, i) => ({
    id: i, title: m.name, byline: [m.service, m.category, ...m.aliases].filter(Boolean).join(' · '),
    compare: async () => {
      const [tag, all] = await Promise.all([api.get<Schemas['Tag']>(`/tags/${id}`), api.get<Schemas['Tags']>('/tags')])
      const name = compareText('name', 'Name', tag.name, m.name)
      const offered = tagNameKey(m.name.trim())
      const same = all.tags.find(t => t.id !== id && tagNameKey(t.name) === offered)
      if (name.length && same) name[0].mergeInto = same.id
      return [
        ...name,
        ...compareList('aliases', 'Other names', tag.aliases.map(x => entry(x)), m.aliases.map(x => entry(x)), [entry(tag.name)]),
        ...compareText('details', 'Description', tag.details, m.description),
        ...compareText('category', 'Category', tag.category, m.category),
      ]
    },
  }))
}
