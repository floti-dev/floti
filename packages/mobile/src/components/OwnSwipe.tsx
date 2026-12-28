import { type ReactElement, useState } from 'react'
import { Gesture, GestureDetector } from 'react-native-gesture-handler'

/**
 * Has the scroll view, the terminal or the web page in it keep a finger that
 * moves it, however fast: a quick one is past where it begins to scroll and
 * where a page begins to turn at once, and the page would take it.
 */
export function OwnSwipe({ children }: { children: ReactElement }) {
  const [scrolls] = useState(() => Gesture.Native().disallowInterruption(true).shouldCancelWhenOutside(false))
  return <GestureDetector gesture={scrolls}>{children}</GestureDetector>
}
