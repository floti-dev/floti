import { type ReactNode, useState } from 'react'
import { View } from 'react-native'
import { space } from '../theme'
import { Button } from './Button'
import { Text } from './Text'

/** A technical reason, or more than one thing, shown once it is asked for. In a row it takes a line of its own. */
export function Details({ children }: { children: ReactNode }) {
  const [open, setOpen] = useState(false)
  return (
    <>
      <Button small label={open ? 'Hide details' : 'Details'} onPress={() => setOpen(!open)} />
      {open && (
        <View style={{ width: '100%', gap: space.md }}>
          {typeof children === 'string' ? (
            <Text size="meta" tone="fgMuted" mono selectable>
              {children}
            </Text>
          ) : (
            children
          )}
        </View>
      )}
    </>
  )
}
