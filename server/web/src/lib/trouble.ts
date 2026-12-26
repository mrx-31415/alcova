import { Problem } from './api'
/** Why there is no answer: the question was wrong, or the server couldn't be asked. Neither is the same as finding nothing. */
export type Trouble = { text: string; wrong: boolean }
export const trouble = (e: unknown): Trouble => ({ text: (e as Error).message, wrong: e instanceof Problem && e.status >= 400 && e.status < 500 })
