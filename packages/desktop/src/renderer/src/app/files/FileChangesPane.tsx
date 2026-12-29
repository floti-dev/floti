import { useEffect, useMemo, useSyncExternalStore, type JSX } from 'react'
import { FileEdits } from '@floti/core/chat'
import { FileChanges, type PanelModes } from '@floti/ui'
import { hostChats } from '../bridge'
import { useChangedFiles } from '../panels/useChangedFiles'

export interface FileChangesPaneProps {
  host: string
  session: number
  path: string
}

/** What a session and those below it changed in one file, read again as they change it. */
export function FileChangesPane({ host, session, path }: FileChangesPaneProps): JSX.Element {
  const edits = useMemo(
    () =>
      new FileEdits((before, limit) =>
        hostChats(host).ask('session:fileEdits', { hostSessionId: session, path, limit, ...(before !== undefined && { before }) })
      ),
    [host, session, path]
  )
  const changed = useChangedFiles(host, session)
  useEffect(() => {
    if (changed.of === 'list') edits.follow(changed, path)
  }, [edits, changed, path])
  return <FileChanges view={useSyncExternalStore(edits.view.subscribe, edits.view.get)} onEarlier={() => edits.showEarlier()} />
}

const CHANGES = 'changes'
const FILE = 'file'

/**
 * The switch between a file's changes and the file itself, which stands with
 * `own`, the ways the file can be shown. None from the changes of a file that is not there.
 */
export function changesModes(
  shown: boolean,
  isThere: boolean,
  own: PanelModes | undefined,
  onShow: (shown: boolean) => void
): PanelModes | undefined {
  if (shown && !isThere) return undefined
  const options = own?.options ?? [{ id: FILE, name: 'File' }]
  return {
    label: 'Show as',
    title: own?.title,
    options: [{ id: CHANGES, name: 'Changes' }, ...options],
    chosen: shown ? CHANGES : (own?.chosen ?? FILE),
    onChoose: (id) => {
      onShow(id === CHANGES)
      if (id !== CHANGES) own?.onChoose(id)
    }
  }
}
