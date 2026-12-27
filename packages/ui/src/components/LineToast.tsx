import { useEffect, useEffectEvent, useState, type JSX } from 'react'
import { cn } from '../lib/cn'
import { IconButton } from './IconButton'
import { CloseIcon } from './icons'

/** How long a toast that only tells something stands. */
export const TOLD_MS = 6000

export interface LineToastProps {
  text: string
  /** It says that something failed, and so stays until it is closed. */
  failed: boolean
  onDismiss: () => void
}

/** One line over the panels: what was done, which goes by itself, or what failed. */
export function LineToast({ text, failed, onDismiss }: LineToastProps): JSX.Element {
  const [isPointed, setIsPointed] = useState(false)
  const dismiss = useEffectEvent(onDismiss)
  const goes = !failed && !isPointed
  useEffect(() => {
    if (!goes) return undefined
    const timer = setTimeout(() => dismiss(), TOLD_MS)
    return () => clearTimeout(timer)
  }, [goes, text])
  return (
    <div
      role="status"
      onPointerEnter={() => setIsPointed(true)}
      onPointerLeave={() => setIsPointed(false)}
      className={cn('pointer-events-auto flex max-w-2xl items-start gap-3 popup py-2.5 pr-2.5 pl-3.5 text-secondary', failed ? 'text-danger' : 'text-fg')}
    >
      <span className="min-w-0 py-px">{text}</span>
      <IconButton size="xs" label="Dismiss" onClick={onDismiss}>
        <CloseIcon width={12} height={12} />
      </IconButton>
    </div>
  )
}
