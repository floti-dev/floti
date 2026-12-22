import { useEffect, useState } from 'react'
import { type PhoneKey, phoneKey } from '../native/keys'

/** The phone's public key, null until it is read, or why it could not be. */
export function usePhoneKey(): { key: PhoneKey | null; failure: string | null } {
  const [read, setRead] = useState<{ key: PhoneKey | null; failure: string | null }>({ key: null, failure: null })
  useEffect(() => {
    let shown = true
    phoneKey().then(
      (key) => {
        if (shown) setRead({ key, failure: null })
      },
      (error: unknown) => {
        if (shown) setRead({ key: null, failure: error instanceof Error ? error.message : String(error) })
      }
    )
    return () => {
      shown = false
    }
  }, [])
  return read
}
