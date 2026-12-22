import * as Clipboard from 'expo-clipboard'
import { useEffect, useState } from 'react'

/** How long a button says "Copied". */
const SAID = 2_000

/** Copies `text`, and says for a moment that it did. */
export function useCopy(text: string): { copied: boolean; copy: () => void } {
  const [times, setTimes] = useState(0)
  useEffect(() => {
    if (times === 0) return
    const timer = setTimeout(() => setTimes(0), SAID)
    return () => clearTimeout(timer)
  }, [times])
  const copy = () => void Clipboard.setStringAsync(text).then(() => setTimes((n) => n + 1))
  return { copied: times > 0, copy }
}
