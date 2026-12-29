import { useEffect, useState } from 'react'
import { withChanges, type ChangedFiles } from '@floti/core/chat'
import { hostChats } from '../bridge'

/** The files a session and those below it changed: `none` until its host has said, `unserved` by a host before protocol 4.43. */
export type Changed = { readonly of: 'none' } | { readonly of: 'unserved' } | ({ readonly of: 'list' } & ChangedFiles)

const NONE: Changed = { of: 'none' }

/** What a session and those below it changed, followed for as long as this is drawn. */
export function useChangedFiles(host: string, session: number): Changed {
  const [changed, setChanged] = useState<Changed>(NONE)
  useEffect(() => {
    const following = hostChats(host).follow('session:changes', session, {
      snapshot: (state) => setChanged({ of: 'list', ...state }),
      event: (event) => setChanged((held) => (held.of === 'list' ? { of: 'list', ...withChanges(held, event) } : held)),
      refused: () => setChanged({ of: 'unserved' })
    })
    return () => {
      following.unsubscribe()
      setChanged(NONE)
    }
  }, [host, session])
  return changed
}
