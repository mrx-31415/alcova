/** The ready-made themes. Their colours live in themes.css; the first is today's look and the fallback. */
export const THEMES = [
  { id: 'alcova', name: 'Alcova', hint: 'Petrol and lilac', own: true },
  { id: 'midnight', name: 'Midnight', hint: 'Pure black for OLED', own: true },
  { id: 'ember', name: 'Ember', hint: 'Black and orange', own: true },
  { id: 'forest', name: 'Forest', hint: 'Deep green and moss', own: true },
  { id: 'neon', name: 'Night drive', hint: '80s neon', own: true },
  { id: 'contrast', name: 'High contrast', hint: 'Easiest to read', own: true },
  { id: 'onyx', name: 'Onyx', hint: 'One Dark Pro', own: false },
  { id: 'amber', name: 'Amber', hint: 'Ayu', own: false },
  { id: 'monolith', name: 'Monolith', hint: 'Monokai', own: false },
  { id: 'outrun', name: 'Outrun', hint: "Synthwave '84", own: false },
  { id: 'ultraviolet', name: 'Ultraviolet', hint: 'Shades of Purple', own: false },
  { id: 'hearth', name: 'Hearth', hint: 'Gruvbox', own: false }
] as const

export type Theme = (typeof THEMES)[number]['id']
/** A ready-made theme, or your own from a file (see custom.ts). */
export type Choice = Theme | 'custom'

/** A stored value from an older or newer version may name a theme this one lacks: then it is today's look.
 *  So is "custom" once its file is gone or no longer passes. */
export function theme(stored: string | null | undefined, custom = false): Choice {
  if (stored === 'custom' && custom) return 'custom'
  return THEMES.find(t => t.id === stored)?.id ?? 'alcova'
}
