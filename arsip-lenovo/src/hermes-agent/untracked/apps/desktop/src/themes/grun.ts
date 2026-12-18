import type { DesktopTheme } from './types'
import palette from './grun.css?raw'

const ivory = '#F6F3EA'
const sand = '#E8DDCB'
const sage = '#DCE7DB'
const forest = '#233D2E'
const ink = '#1B3025'

export const grunTheme: DesktopTheme = {
  name: 'grun',
  label: 'GRÜN Resort',
  description: 'GRÜN Resort light and dark palettes',
  colors: {
    background: ivory, foreground: ink, card: ivory, cardForeground: ink,
    muted: sand, mutedForeground: '#495D50', popover: ivory, popoverForeground: ink,
    primary: forest, primaryForeground: ivory, secondary: sand, secondaryForeground: ink,
    accent: sage, accentForeground: ink, border: '#B9B2A2', input: '#807E70',
    ring: forest, destructive: '#A12F39', destructiveForeground: ivory,
    sidebarBackground: sand, sidebarBorder: '#B9B2A2', userBubble: sage, userBubbleBorder: '#A5B6A5'
  },
  darkColors: {
    background: '#14241B', foreground: ivory, card: ink, cardForeground: ivory,
    muted: '#304739', mutedForeground: '#C1D0C3', popover: forest, popoverForeground: ivory,
    primary: sage, primaryForeground: ink, secondary: forest, secondaryForeground: ivory,
    accent: '#375243', accentForeground: ivory, border: '#536E5B', input: '#839988',
    ring: sage, destructive: '#FFA5AE', destructiveForeground: '#36191E',
    sidebarBackground: ink, sidebarBorder: '#536E5B', userBubble: '#304739', userBubbleBorder: '#536E5B'
  },
  customCSS: palette
}
