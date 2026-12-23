import { useEffect, useState } from 'react'
import { View } from 'react-native'
import { clock } from '../session/clock'
import { Spinner } from './Spinner'

/** In place of what is on its way. Told only after a moment: most of it is there before that. */
export function Loading() {
  const [late, setLate] = useState(false)
  useEffect(() => clock.after(300, () => setLate(true)), [])
  return <View style={{ flex: 1, alignItems: 'center', paddingTop: 56 }}>{late && <Spinner size={22} />}</View>
}
