import { useEffect, useState } from 'react'
import { AppState, StyleSheet, View } from 'react-native'
import { Text } from '../../components/Text'
import { fitToPhone } from '../../native/storage'
import type { TerminalId } from '../../runtime/types'
import { makeStyles, radius, space } from '../../theme'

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

/** Says over a terminal that its session ended, or its shell: in its place where there is no screen of it, and at its foot otherwise. */
export function Ended({ kind, hasScreen }: { kind: TerminalId['kind']; hasScreen: boolean }) {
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
        {kind === 'session' ? 'This session has ended' : 'This terminal has closed'}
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
    // On under the corners of the sheet at the foot.
    bottom: -radius.sheet,
    paddingHorizontal: space.xl,
    paddingTop: space.md,
    paddingBottom: space.md + radius.sheet,
    backgroundColor: colors.bg
  }
}))
