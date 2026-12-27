import { StackActions } from '@react-navigation/native'
import { createContext, use } from 'react'
import { isWhole, wholePath } from '../../../../core/src/chat/paths'
import { useAppNavigation } from '../../navigation/types'
import type { HostId } from '../../runtime/types'
import { namesPlace, type Place } from '../files'
import { GoToContext } from '../goTo'
import { filePanelKey } from '../panels'

/** The folder the session on the screen works in, or null where it is not known. */
export const FolderContext = createContext<string | null>(null)

/** The host whose files are named on the screen, or null where none can be opened. */
export const FilesHostContext = createContext<HostId | null>(null)

/**
 * Opens one of a host's files by its whole path. It has a page of its own over
 * this one, a file's page too, unless it is among the session's pages already
 * and no place in it is named: that page stays where it was read.
 */
export function useOpenPath(): (hostId: HostId, path: string, place?: Place) => void {
  const goTo = use(GoToContext)
  const navigation = useAppNavigation()
  return (hostId, path, place = {}) => {
    if (!namesPlace(place) && goTo?.(filePanelKey(path))) return
    navigation.dispatch(StackActions.push('File', { hostId, path, ...place }))
  }
}

/**
 * What opens a file that is named here, or undefined where it cannot be told
 * which it is. `atEnd` opens it at its last line.
 */
export function useOpenFile(): (named: string, atEnd?: boolean) => (() => void) | undefined {
  const hostId = use(FilesHostContext)
  const folder = use(FolderContext)
  const open = useOpenPath()
  return (named, atEnd) => {
    const from = folder ?? (isWhole(named) ? named : null)
    if (hostId === null || from === null) return undefined
    const path = wholePath(named, from)
    return () => open(hostId, path, { atEnd })
  }
}
