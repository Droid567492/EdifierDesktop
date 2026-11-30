export type ThemeId =
  | 'studio-amber'
  | 'midnight-cyan'
  | 'emerald-console'
  | 'crimson-noir'
  | 'studio-light'

export interface ThemeOption {
  id: ThemeId
  label: string
  swatches: [string, string, string]
}

export const DEFAULT_THEME_ID: ThemeId = 'studio-amber'
const STORAGE_KEY = 'edifier_desktop_theme'

export const THEMES: ThemeOption[] = [
  {
    id: 'studio-amber',
    label: 'Studio Amber',
    swatches: ['#0c0e13', '#f59e0b', '#38bdf8'],
  },
  {
    id: 'midnight-cyan',
    label: 'Midnight Cyan',
    swatches: ['#08101c', '#38bdf8', '#818cf8'],
  },
  {
    id: 'emerald-console',
    label: 'Emerald Console',
    swatches: ['#09120f', '#10b981', '#2dd4bf'],
  },
  {
    id: 'crimson-noir',
    label: 'Crimson Noir',
    swatches: ['#110c0f', '#f43f5e', '#fb923c'],
  },
  {
    id: 'studio-light',
    label: 'Daylight Studio',
    swatches: ['#f1f5f9', '#d97706', '#0284c7'],
  },
]

const VALID_THEME_IDS = new Set<ThemeId>(THEMES.map((t) => t.id))

export function loadSavedTheme(): ThemeId {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY)
    if (raw && VALID_THEME_IDS.has(raw as ThemeId)) {
      return raw as ThemeId
    }
  } catch {
    // ignore storage access errors
  }
  return DEFAULT_THEME_ID
}

export function applyTheme(id: ThemeId): void {
  const safeId = VALID_THEME_IDS.has(id) ? id : DEFAULT_THEME_ID
  document.documentElement.dataset.theme = safeId
  try {
    window.localStorage.setItem(STORAGE_KEY, safeId)
  } catch {
    // ignore storage access errors
  }
}
