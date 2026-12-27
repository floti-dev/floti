import { createContext, use } from 'react'
import { isWhole, wholePath } from '../../../../core/src/chat/paths'
import { useAppNavigation } from '../../navigation/types'
import type { HostId } from '../../runtime/types'
import { GoToContext } from '../goTo'
import { filePanelKey } from '../panels'

/** The folder the session on the screen works in, or null where it is not known. */
export const FolderContext = createContext<string | null>(null)

/** The host whose files are named on the screen, or null where none can be opened. */
export const FilesHostContext = createContext<HostId | null>(null)

/**
 * What opens a file that is named here, or undefined where it cannot be told
 * which it is. It has a page of its own over this one, which its host keeps
 * nothing of, unless it is among the session's pages already. `atEnd` opens it
 * at its last line.
 */
export function useOpenFile(): (named: string, atEnd?: boolean) => (() => void) | undefined {
  const hostId = use(FilesHostContext)
  const folder = use(FolderContext)
  const goTo = use(GoToContext)
  const navigation = useAppNavigation()
  return (named, atEnd) => {
    const from = folder ?? (isWhole(named) ? named : null)
    if (hostId === null || from === null) return undefined
    const path = wholePath(named, from)
    return () => {
      if (!goTo?.(filePanelKey(path))) navigation.navigate('File', { hostId, path, atEnd })
    }
  }
}
