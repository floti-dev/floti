import { useState } from 'react'
import { Button } from './Button'
import { Text } from './Text'

/** A technical reason, shown once it is asked for. In a row it takes a line of its own. */
export function Details({ children }: { children: string }) {
  const [open, setOpen] = useState(false)
  return (
    <>
      <Button small label={open ? 'Hide details' : 'Details'} onPress={() => setOpen(!open)} />
      {open && (
        <Text size="meta" tone="fgMuted" mono selectable style={{ width: '100%' }}>
          {children}
        </Text>
      )}
    </>
  )
}
