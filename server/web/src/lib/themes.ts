/** The ready-made themes. Their colours live in themes.css; the first is Alcova's own look, and the fallback. */
export const THEMES = [
  { id: 'aurora', name: 'Aurora', hint: 'Night blue under green northern lights', group: 'Sky and neon', backdrop: 'fells', morning: 'daybreak' },
  { id: 'midnight', name: 'Midnight', hint: 'True black, made for OLED screens', group: 'Sky and neon', backdrop: 'crescent' },
  { id: 'nightfall', name: 'Nightfall', hint: 'Dusky blue-grey, after Tokyo Night', group: 'Sky and neon', backdrop: 'cloudsea' },
  { id: 'nucleus', name: 'Nucleus', hint: 'Blue glow around a warm core', group: 'Sky and neon', backdrop: 'nucleus' },
  { id: 'ultraviolet', name: 'Ultraviolet', hint: 'Rich purple and bright yellow', group: 'Sky and neon', backdrop: 'ringed' },
  { id: 'neon', name: 'Night drive', hint: 'City lights in pink and cyan', group: 'Sky and neon', backdrop: 'city' },
  { id: 'outrun', name: 'Outrun', hint: 'A purple sunset from the 80s', group: 'Sky and neon', backdrop: 'synthwave' },
  { id: 'sprout', name: 'Sprout', hint: 'Slate with fresh green', group: 'Nature and sea', backdrop: 'thicket' },
  { id: 'forest', name: 'Forest', hint: 'Deep woodland green and moss', group: 'Nature and sea', backdrop: 'woods' },
  { id: 'ember', name: 'Ember', hint: 'Near black with glowing orange', group: 'Nature and sea', backdrop: 'volcano' },
  { id: 'amber', name: 'Amber', hint: 'Slate blue with golden light, after Ayu', group: 'Nature and sea', backdrop: 'sands' },
  { id: 'blossom', name: 'Blossom', hint: 'Dusky plum and cherry pink', group: 'Nature and sea', backdrop: 'cherry' },
  { id: 'lagoon', name: 'Lagoon', hint: 'Dark water and bright turquoise', group: 'Nature and sea', backdrop: 'shallows' },
  { id: 'abyss', name: 'Deep sea', hint: 'A whale where the light ends', group: 'Nature and sea', backdrop: 'whale' },
  { id: 'reef', name: 'Coral reef', hint: 'Warm coral in turquoise water', group: 'Nature and sea', backdrop: 'reef' },
  { id: 'egypt', name: 'Egypt', hint: 'Sand, gold and Egyptian blue', group: 'Places', backdrop: 'giza' },
  { id: 'ireland', name: 'Ireland', hint: 'Wet grass, slate sky and grey sea', group: 'Places', backdrop: 'coast' },
  { id: 'iceland', name: 'Iceland', hint: 'Black ash, yellow grass and ice', group: 'Places', backdrop: 'ash' },
  { id: 'kyoto', name: 'Kyoto', hint: 'Ink blue and vermilion in the mist', group: 'Places', backdrop: 'torii' },
  { id: 'library', name: 'Library', hint: 'Dark wood and a green lamp', group: 'Places', backdrop: 'library' },
  { id: 'hearth', name: 'Hearth', hint: 'Earthy and warm, after Gruvbox', group: 'Places', backdrop: 'coals' },
  { id: 'onyx', name: 'Onyx', hint: 'Cool slate grey, after One Dark', group: 'Materials', backdrop: 'onyx' },
  { id: 'lapis', name: 'Lapis', hint: 'Royal blue with touches of gold', group: 'Materials', backdrop: 'lapis' },
  { id: 'copper', name: 'Copper', hint: 'Warm brown, copper and patina', group: 'Materials', backdrop: 'patina' },
  { id: 'garnet', name: 'Garnet', hint: 'Dark wine and ruby red', group: 'Materials', backdrop: 'peak' },
  { id: 'monolith', name: 'Monolith', hint: 'Olive grey and hot pink, after Monokai', group: 'Materials', backdrop: 'slab' },
  { id: 'deco', name: 'Art deco', hint: 'Black, brass and emerald', group: 'Materials', backdrop: 'spire' },
  { id: 'stained', name: 'Stained glass', hint: 'Coloured light in a dark church', group: 'Materials', backdrop: 'stained' },
  // The look until 0.4. Its id stays, as theme files are based on it, and people may have picked it.
  { id: 'alcova', name: 'Petrol and lilac', hint: 'Deep petrol with soft lilac', group: 'Simple', backdrop: 'pavilion' },
  { id: 'sorbet', name: 'Sorbet', hint: 'Peach, mint and lilac pastels', group: 'Simple', backdrop: 'cloudbanks' },
  { id: 'inkwash', name: 'Ink wash', hint: 'Black, white and a hint of paper', group: 'Simple', backdrop: 'ink' },
  { id: 'contrast', name: 'High contrast', hint: 'The strongest colours, easiest to read', group: 'Simple' },
] as const

export type Theme = (typeof THEMES)[number]['id']
/** The headings they are listed under, in this order. */
export const GROUPS = [...new Set(THEMES.map(t => t.group))]

/** How scene cards are laid out: a choice of its own, that no theme changes. The first is used until another is picked. */
export const CARDS = [
  { id: 'over', name: 'On the picture' }, { id: 'below', name: 'Text below' }, { id: 'glass', name: 'Glass label' }, { id: 'big', name: 'Big first' }, { id: 'list', name: 'List' },
  { id: 'wall', name: 'Picture wall' }, { id: 'board', name: 'Storyboard' }, { id: 'table', name: 'Table' },
] as const
export type Cards = (typeof CARDS)[number]['id']
/** The layout in use. Up to 0.4 a theme could decide it: who left it to that keeps the one they had (before). */
export const cards = (stored?: string | null, before?: string | null): Cards => [stored, before].flatMap(c => CARDS.find(x => x.id === c)?.id ?? [])[0] ?? CARDS[0].id
/** What is drawn behind the page, also a choice of its own. "theme" is what the theme has: one it names, or its own glow, grid or grain. */
export const BACKDROPS = [
  { id: 'theme', name: "Theme's choice" }, { id: 'plain', name: 'Plain' },
  // Paintings (paintings.ts), and then what is drawn in the theme's colours.
  { id: 'fells', name: 'Snowy fells' }, { id: 'daybreak', name: 'Daybreak' }, { id: 'pavilion', name: 'Pavilion' }, { id: 'crescent', name: 'Crescent moon' }, { id: 'cloudsea', name: 'Above the clouds' }, { id: 'onyx', name: 'Banded stone' }, { id: 'lapis', name: 'Veins of gold' }, { id: 'shallows', name: 'Shallow water' },
  { id: 'thicket', name: 'Thicket' }, { id: 'woods', name: 'Deep woods' }, { id: 'patina', name: 'Patina' }, { id: 'volcano', name: 'Volcano' }, { id: 'coals', name: 'Embers in the dark' }, { id: 'sands', name: 'Evening sand' }, { id: 'giza', name: 'Giza' }, { id: 'nucleus', name: 'Glowing core' },
  { id: 'coast', name: 'Green coast' }, { id: 'ash', name: 'Black ash' }, { id: 'whale', name: 'Whale' }, { id: 'reef', name: 'Coral garden' }, { id: 'torii', name: 'Torii' }, { id: 'spire', name: 'Spire' }, { id: 'stained', name: 'Coloured light' }, { id: 'library', name: 'Reading lamp' },
  { id: 'peak', name: 'Red peak' }, { id: 'cherry', name: 'Cherry blossom' }, { id: 'cloudbanks', name: 'Cloud banks' }, { id: 'synthwave', name: 'Synthwave' }, { id: 'ringed', name: 'Ringed planet' }, { id: 'slab', name: 'Standing stone' }, { id: 'ink', name: 'Ink mountains' },
  { id: 'aurora', name: 'Aurora' }, { id: 'sunrise', name: 'Sunrise' }, { id: 'stems', name: 'Old forest' }, { id: 'leaves', name: 'Leaves' }, { id: 'clouds', name: 'Clouds' }, { id: 'dunes', name: 'Dunes' }, { id: 'pyramid', name: 'Pyramid' }, { id: 'redsun', name: 'Red sun' }, { id: 'fan', name: 'Fan' }, { id: 'embers', name: 'Embers' }, { id: 'flame', name: 'Flame' }, { id: 'arcade', name: 'Arcade' }, { id: 'city', name: 'City' }, { id: 'retro', name: 'Retro sunset' },
  { id: 'planets', name: 'Planets' }, { id: 'moons', name: 'Moon phases' }, { id: 'slabs', name: 'Standing stones' }, { id: 'marble', name: 'Marble' }, { id: 'cogs', name: 'Clockwork' }, { id: 'threads', name: 'Threads' }, { id: 'window', name: 'Window' }, { id: 'arches', name: 'Arches' }, { id: 'ridgelines', name: 'Ridgelines' }, { id: 'swell', name: 'Swell' }, { id: 'prism', name: 'Prism' }, { id: 'spiral', name: 'Spiral' }, { id: 'contours', name: 'Contours' },
  { id: 'soft', name: 'Soft light' }, { id: 'gradient', name: 'Gradient' }, { id: 'facets', name: 'Facets' },
  { id: 'layers', name: 'Layers' }, { id: 'rings', name: 'Rings' }, { id: 'beams', name: 'Beams' }, { id: 'silk', name: 'Silk' }, { id: 'bokeh', name: 'Bokeh' },
  { id: 'halftone', name: 'Halftone' }, { id: 'stars', name: 'Constellation' }, { id: 'grain', name: 'Film grain' },
] as const
export type Backdrop = (typeof BACKDROPS)[number]['id']
export type Texture = Exclude<Backdrop, 'theme'>
export function backdrop(stored: string | null | undefined, theme: Theme, own?: Texture, light = false): Backdrop {
  const b = BACKDROPS.find(x => x.id === stored)?.id ?? 'theme', t: { id: Theme; backdrop?: Texture; /** In its light version, where a night sky looks odd. */ morning?: Texture } = THEMES.find(x => x.id === theme)!
  return b === 'theme' ? own ?? (light ? t.morning : undefined) ?? t.backdrop ?? 'theme' : b
}
/** A ready-made theme, or your own from a file (see custom.ts). */
export type Choice = Theme | 'custom'

/** A stored value from an older or newer version may name a theme this one lacks: then it is Alcova's own look.
 *  So is "custom" once its file is gone or no longer passes. */
export function theme(stored: string | null | undefined, custom = false): Choice {
  if (stored === 'custom' && custom) return 'custom'
  return THEMES.find(t => t.id === stored)?.id ?? 'aurora'
}
