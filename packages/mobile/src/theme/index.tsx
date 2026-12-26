import * as SystemUI from 'expo-system-ui'
import { createContext, type ReactNode, use, useEffect, useMemo, useState } from 'react'
import { AccessibilityInfo, Appearance, StatusBar, StyleSheet, type TextStyle, type ViewStyle } from 'react-native'
import { PHONE_THEME, type Theme, themeBy } from './tokens'

export * from './tokens'

interface Look {
  readonly theme: Theme
  readonly reducedMotion: boolean
}

const LookContext = createContext<Look>({ theme: themeBy(PHONE_THEME), reducedMotion: false })

/** Draws what is in it in the built-in theme of that id, whether the phone is in light or dark. */
export function ThemeProvider({ id = PHONE_THEME, children }: { id?: string; children: ReactNode }) {
  const theme = themeBy(id)
  const reducedMotion = useSystemReducedMotion()
  const look = useMemo(() => ({ theme, reducedMotion }), [theme, reducedMotion])
  useEffect(() => {
    // What shows before the first frame, and behind the keyboard as it moves.
    void SystemUI.setBackgroundColorAsync(theme.colors.bg)
    // The system's own dialogs over the app. Its keyboard keeps the look the user gave it.
    Appearance.setColorScheme(theme.kind)
  }, [theme])
  return (
    <LookContext value={look}>
      <StatusBar barStyle={theme.kind === 'dark' ? 'light-content' : 'dark-content'} />
      {children}
    </LookContext>
  )
}

/** Draws what is in it in the built-in theme of that id, over whatever the app is in. */
export function InTheme({ id, children }: { id: string; children: ReactNode }) {
  const reducedMotion = useReducedMotion()
  const look = useMemo(() => ({ theme: themeBy(id), reducedMotion }), [id, reducedMotion])
  return <LookContext value={look}>{children}</LookContext>
}

export function useTheme(): Theme {
  return use(LookContext).theme
}

/**
 * Whether the user asked the OS for less motion. Reanimated's animations ask
 * for themselves; anything else that moves asks this.
 */
export function useReducedMotion(): boolean {
  return use(LookContext).reducedMotion
}

/**
 * A hook answering styles made from the theme, made once for each: the way a
 * component gets a colour.
 */
export function makeStyles<T extends Record<string, ViewStyle | TextStyle>>(make: (theme: Theme) => T): () => T {
  const made = new Map<Theme, T>()
  return () => {
    const theme = useTheme()
    const known = made.get(theme)
    if (known) return known
    const styles = StyleSheet.create(make(theme))
    made.set(theme, styles)
    return styles
  }
}

function useSystemReducedMotion(): boolean {
  const [reduced, setReduced] = useState(false)
  useEffect(() => {
    let told = false
    const listening = AccessibilityInfo.addEventListener('reduceMotionChanged', (next) => {
      told = true
      setReduced(next)
    })
    void AccessibilityInfo.isReduceMotionEnabled().then((now) => {
      if (!told) setReduced(now)
    })
    return () => listening.remove()
  }, [])
  return reduced
}
