import { hostOf, LOCAL_HOST_KEY, paneId, type ProjectKind } from '@floti/core/types'
import {
  AgentCardIcon,
  ArtifactIcon,
  FolderIcon,
  GearIcon,
  HistoryIcon,
  PROJECT_KIND_ICON,
  WarnIcon,
  type PageHeaderProps
} from '@floti/ui'
import type { PageRef } from '../arrangements'

export interface PageFacts {
  hostName: (host: string) => string
  projectOf: (host: string, path: string) => { name: string; kind: ProjectKind } | undefined
  /** Whether an agent's file cannot be loaded, by its page. */
  isBad: (page: string) => boolean
  /** Whether something typed in a page is not saved, by its page. */
  isUnsaved: (page: string) => boolean
}

const BOX = { width: 16, height: 16 }

/** What the header of a page over the panels says. There is always one: a page that is not drawn would still keep the keys from the panels. */
export function pageHead(ref: PageRef, { hostName, projectOf, isBad, isUnsaved }: PageFacts): Omit<PageHeaderProps, 'onClose'> {
  const host = hostOf(ref)
  const there = host === LOCAL_HOST_KEY ? [] : [hostName(host)]
  const unsaved = isUnsaved(paneId(ref)) ? ['Not saved'] : []
  switch (ref.kind) {
    case 'project': {
      const project = projectOf(host, ref.path)
      if (project === undefined) return { name: ref.path.split(/[\\/]/).filter(Boolean).at(-1) ?? ref.path, apart: 'project', icon: <FolderIcon {...BOX} />, facts: [...there, ref.path] }
      const Icon = PROJECT_KIND_ICON[project.kind]
      return { name: project.name, apart: 'project', icon: <Icon {...BOX} />, facts: [...there, ref.path] }
    }
    case 'artifacts':
      return { name: 'Artifacts', icon: <ArtifactIcon {...BOX} />, facts: [] }
    case 'settings':
      return { name: 'Settings', icon: <GearIcon {...BOX} />, facts: [] }
    case 'agent':
      return {
        name: ref.name,
        apart: 'role',
        icon: isBad(paneId(ref)) ? <WarnIcon {...BOX} className="text-danger" /> : <AgentCardIcon {...BOX} />,
        facts: [isBad(paneId(ref)) ? `Floti cannot load ${ref.name}.md` : 'Role', ...there, ...unsaved]
      }
    case 'agent-draft':
      return {
        name: 'New role',
        icon: <AgentCardIcon {...BOX} />,
        facts: [...(ref.copyOf === null ? [] : [`A copy of ${ref.copyOf}`]), ...there, 'Not saved']
      }
    case 'conversation':
      return { name: ref.title, apart: 'conversation', icon: <HistoryIcon {...BOX} />, facts: [ref.project, ...there, 'Read only'] }
    case 'restore':
      return { name: 'Resume sessions', icon: <HistoryIcon {...BOX} />, facts: [] }
  }
}
