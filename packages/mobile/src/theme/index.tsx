import { NavigationBar } from 'expo-navigation-bar'
import * as SystemUI from 'expo-system-ui'
import { createContext, type ReactNode, use, useEffect, useMemo, useState } from 'react'
import { AccessibilityInfo, Appearance, StatusBar, StyleSheet, type TextStyle, type ViewStyle } from 'react-native'
import type { ThemeKind } from '../../../core/src/theme/themes'
import { type Choice, themeOf } from './choice'
import { PHONE_THEME, type Theme, themeBy } from './tokens'

export * from './choice'
export * from './tokens'

interface Look {
  readonly theme: Theme
  readonly reducedMotion: boolean
}

const LookContext = createContext<Look>({ theme: themeBy(PHONE_THEME), reducedMotion: false })

/** Draws what is in it in what the user chose. */
export function ThemeProvider({ choice, children }: { choice: Choice; children: ReactNode }) {
  const [phone, setPhone] = useState(kindOfPhone)
  const reducedMotion = useSystemReducedMotion()
  const theme = themeOf(choice, phone)
  const look = useMemo(() => ({ theme, reducedMotion }), [theme, reducedMotion])
  const matches = choice.theme === null
  useEffect(() => {
    const listening = Appearance.addChangeListener(() => setPhone(kindOfPhone()))
    return () => listening.remove()
  }, [])
  useEffect(() => {
    // The system's own dialogs over the app. Its keyboard keeps the look the user gave it.
    // Told a kind, the phone answers with that one: only `auto` has it say its own again.
    Appearance.setColorScheme(matches ? 'auto' : theme.kind)
    setPhone(kindOfPhone())
  }, [matches, theme.kind])
  useEffect(() => {
    // What shows before the first frame, and behind the keyboard as it moves.
    void SystemUI.setBackgroundColorAsync(theme.colors.bg)
  }, [theme.colors.bg])
  return (
    <LookContext value={look}>
      <Bars kind={theme.kind} />
      {children}
    </LookContext>
  )
}

/** Draws what is in it in the built-in theme of that id, over whatever the app is in, the phone's bars with it. */
export function InTheme({ id, children }: { id: string; children: ReactNode }) {
  const reducedMotion = useReducedMotion()
  const look = useMemo(() => ({ theme: themeBy(id), reducedMotion }), [id, reducedMotion])
  return (
    <LookContext value={look}>
      <Bars kind={look.theme.kind} />
      {children}
    </LookContext>
  )
}

/** The phone's own bars over the app: the last one drawn is the one that counts. */
function Bars({ kind }: { kind: ThemeKind }) {
  return (
    <>
      <StatusBar barStyle={kind === 'dark' ? 'light-content' : 'dark-content'} />
      <NavigationBar style={kind === 'dark' ? 'light' : 'dark'} />
    </>
  )
}

const kindOfPhone = (): ThemeKind => (Appearance.getColorScheme() === 'light' ? 'light' : 'dark')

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
