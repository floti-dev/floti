import type { JSX } from 'react'
import { FilesStatusNote, FilesTree, type FilesTreeProps } from '@floti/ui'
import { useFilesTree } from './useFilesTree'

export interface FilesPaneProps
  extends Pick<FilesTreeProps, 'selectedPath' | 'onOpen' | 'onReveal' | 'onCopyPath' | 'onOpenInEditor' | 'onGoToFile'> {
  host: string
  root: string
  /** Whether the window is connected to its host. */
  isReached: boolean
  /** The project's name. */
  name: string
}

/** A project's folder tree, in its panel. */
export function FilesPane({ host, root, isReached, name, ...rows }: FilesPaneProps): JSX.Element {
  const { dirs, expanded, loading, toggle, status } = useFilesTree(root, host, isReached)
  return (
    <div data-files-panel={root} className="flex h-full min-h-0 flex-col pt-2">
      <FilesTree rootLabel={name} dirs={dirs} expanded={expanded} loading={loading} status={status} onToggleDir={toggle} {...rows} />
      <FilesStatusNote status={status} />
    </div>
  )
}
