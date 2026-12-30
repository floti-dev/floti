import type { JSX } from 'react'
import { USE_OTHER, type Shows } from '@floti/core/speech'
import { Button } from '../Button'

export interface UseOtherProps {
  /** Which of the two texts is there now. */
  shows: Shows
  onSwap: () => void
  className?: string | undefined
}

/** Puts the text as it was said in place of the improved one, and back. */
export function UseOther({ shows, onSwap, className }: UseOtherProps): JSX.Element {
  return (
    // The keyboard stays where the words are.
    <Button kind="quiet" size="sm" className={className} onMouseDown={(event) => event.preventDefault()} onClick={onSwap}>
      {USE_OTHER[shows]}
    </Button>
  )
}
