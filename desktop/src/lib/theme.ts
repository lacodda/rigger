import { initTheme as init, useTheme as use, type Theme } from 'dowel-ui'

const KEY = 'rigger.theme'

export const THEMES = ['system', 'light', 'dark'] as const satisfies readonly Theme[]

export const initTheme = () => init(KEY)
export const useTheme = () => use(KEY)
