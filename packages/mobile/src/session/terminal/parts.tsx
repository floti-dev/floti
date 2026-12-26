import { useEffect, useState } from 'react'
import { AppState, StyleSheet, View } from 'react-native'
import { Text } from '../../components/Text'
import { fitToPhone } from '../../native/storage'
import { makeStyles, space } from '../../theme'

/** The terminal's ground is its own in every theme (DESIGN.md, "Foreign-ground islands"). */
export const GROUND = '#11121a'

let fit: Promise<boolean> | null = null

/** What the user last chose, for every terminal. */
export function readFit(): Promise<boolean> {
  fit ??= fitToPhone.load().catch(() => false)
  return fit
}

export function keepFit(on: boolean): void {
  fit = Promise.resolve(on)
  fitToPhone.save(on).catch((error: unknown) => console.warn('Failed keeping how terminals are laid out:', error))
}

/** Whether the app is in front, a system sheet over it or not. */
export function useInFront(): boolean {
  const [inFront, setInFront] = useState(AppState.currentState !== 'background')
  useEffect(() => {
    const following = AppState.addEventListener('change', (state) => setInFront(state !== 'background'))
    return () => following.remove()
  }, [])
  return inFront
}

/** Says over a terminal that its session ended: in its place where there is no screen of it, and at its foot otherwise. */
export function Ended({ hasScreen }: { hasScreen: boolean }) {
  const styles = useStyles()
  if (hasScreen) {
    return (
      <View style={styles.ended}>
        <Text size="small" tone="fgMuted">
          Terminal closed
        </Text>
      </View>
    )
  }
  return (
    <View style={styles.none}>
      <Text size="strong" style={styles.centered}>
        This session has ended
      </Text>
    </View>
  )
}

const useStyles = makeStyles(({ colors }) => ({
  none: {
    ...StyleSheet.absoluteFill,
    alignItems: 'center',
    gap: space.md,
    paddingTop: 56,
    paddingHorizontal: space.xxl,
    backgroundColor: colors.bg
  },
  centered: { textAlign: 'center' },
  ended: {
    position: 'absolute',
    left: 0,
    right: 0,
    bottom: 0,
    paddingHorizontal: space.lg,
    paddingVertical: space.md,
    backgroundColor: colors.surfaceRaised,
    borderTopWidth: 1,
    borderTopColor: colors.borderStrong
  }
}))
