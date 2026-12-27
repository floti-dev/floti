import type { JSX, MouseEvent } from 'react'
import { cn } from '../../lib/cn'
import { Button } from '../Button'
import { useOpened } from './context'

interface MoreProps {
  label: string
  onPress: (event: MouseEvent<HTMLElement>) => void
  className?: string | undefined
}

/** The way to the rest of something long. */
export function More({ label, onPress, className }: MoreProps): JSX.Element {
  return (
    <Button kind="quiet" size="xs" className={cn('self-start', className)} onClick={onPress}>
      {label}
    </Button>
  )
}

/** Whether something long is shown whole, and what a button for the rest says and does, or null where there is none. */
export function useWhole(id: string, label: string | null): { whole: boolean; more: Omit<MoreProps, 'className'> | null } {
  const [whole, setWhole] = useOpened(id)
  return { whole, more: whole || label === null ? null : { label, onPress: ({ currentTarget }) => setWhole(true, currentTarget) } }
}
