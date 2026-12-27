import { useEffect } from 'react'
import { Pressable } from 'react-native'
import { clock } from '../session/clock'
import { makeStyles, radius, space } from '../theme'
import { floating } from './foot'
import { Text } from './Text'

/** How long one that passes stays. */
const READ_FOR = 5_000

export interface Saying {
  readonly text: string
  /** Whether it goes by itself. */
  readonly passes: boolean
}

/** One sentence over a page, about what was just pressed. A press takes it away. */
export function Said({ said, onGone }: { said: Saying; onGone: () => void }) {
  const styles = useStyles()
  useEffect(() => (said.passes ? clock.after(READ_FOR, onGone) : undefined), [said, onGone])
  return (
    <Pressable style={styles.said} accessibilityLiveRegion="polite" onPress={onGone}>
      <Text size="secondary">{said.text}</Text>
    </Pressable>
  )
}

const useStyles = makeStyles((theme) => ({
  said: {
    ...floating(theme),
    position: 'absolute',
    top: space.sm,
    alignSelf: 'center',
    maxWidth: '92%',
    paddingVertical: space.md,
    paddingHorizontal: space.lg,
    borderRadius: radius.field
  }
}))
