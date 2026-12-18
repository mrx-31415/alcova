import { api } from './api'
import { app } from './state.svelte'
/** Genders as the databases say them, with what to call each group. */
export const GENDERS = [['FEMALE', 'Women'], ['MALE', 'Men'], ['TRANSGENDER_FEMALE', 'Trans women'], ['TRANSGENDER_MALE', 'Trans men'], ['INTERSEX', 'Intersex'], ['NON_BINARY', 'Non-binary']] as const
/** What to call one person of each gender. */
export const ONE: Record<string, string> = { FEMALE: 'Woman', MALE: 'Man', TRANSGENDER_FEMALE: 'Trans woman', TRANSGENDER_MALE: 'Trans man', INTERSEX: 'Intersex', NON_BINARY: 'Non-binary' }
/** The genders I don't want to see among performers: my own setting, on every device. */
export const hidden = (): string[] => ((app.me?.settings as Record<string, unknown> | undefined)?.hide_genders as string[] | undefined) ?? []
export async function hide(g: string, off: boolean) {
  const now = hidden().filter(x => x !== g), next = off ? [...now, g] : now
  await api.patch('/me', { settings: { hide_genders: next.length ? next : null } })
  if (app.me) app.me.settings = { ...(app.me.settings as object), hide_genders: next.length ? next : undefined } as unknown as typeof app.me.settings
}
