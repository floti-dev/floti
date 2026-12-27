import {
  hostOf,
  LOCAL_HOST_KEY,
  frontPluginPage,
  type ArtifactRef,
  type ProjectKind,
  type PanelRef,
  type SessionRef,
  type TerminalRef
} from '@floti/core/types'
import type { PanelSubject } from '@floti/ui'
import type { PlainTerminal } from '../../../../shared/host/protocol'
import { terminalName, terminalState } from '../plainTerminals'

/** What the window knows of what its panels show. Each answers undefined for a thing it has not. */
export interface PanelFacts {
  sessionOf: (ref: SessionRef) => PanelSubject | undefined
  hostName: (host: string) => string
  /** What a folder's project is called, or the folder's own name. */
  projectOf: (host: string, path: string) => string
  /** A project the window has found, or undefined. */
  projectAt: (host: string, path: string) => { name: string; kind: ProjectKind } | undefined
  terminalOf: (ref: TerminalRef) => PlainTerminal | undefined
  artifactOf: (ref: ArtifactRef) => { title: string } | undefined
  /** Whether anybody who has its link can open an artifact. */
  isPublic: (ref: ArtifactRef) => boolean
  pluginOf: (host: string, id: string) => { name: string; icon: string | null; tabs: Readonly<Record<string, { title: string } | undefined>> } | undefined
  /** A web page, by its number. */
  pageOf: (page: number) => { title: string; url: string; icon: string | null; sharedWith: { name: string } | null } | undefined
  /** Whether a file has changes that are not saved. */
  isUnsaved: (ref: Extract<PanelRef, { kind: 'file' }>) => boolean
  /** The whole path of a file in no folder its host knows, or null for any other. */
  loosePathOf: (ref: Extract<PanelRef, { kind: 'file' }>) => string | null
  /** How a file stands against the last commit, in a few words, or null where there is nothing to say. */
  changesOf: (ref: Extract<PanelRef, { kind: 'file' }>) => string | null
}

const nameOf = (path: string): string => path.split(/[\\/]/).filter((part) => part !== '').at(-1) ?? path

/** The folder a file is in, from its project's on. Empty for one right in it, or not in it at all. */
const folderIn = (root: string, path: string): string =>
  !path.toLowerCase().startsWith(root.toLowerCase()) ? '' : path.slice(root.length).split(/[\\/]/).filter((part) => part !== '').slice(0, -1).join('/')

/**
 * A panel as its header says it: its name, the session it belongs to and what
 * it is. Undefined while the window does not have what it shows.
 */
export function panelSubject(ref: PanelRef, maker: SessionRef | null, facts: PanelFacts): PanelSubject | undefined {
  if (ref.kind === 'session') return facts.sessionOf(ref)
  const host = hostOf(ref)
  const there = host === LOCAL_HOST_KEY ? [] : [facts.hostName(host)]
  const owner = (maker === null ? undefined : facts.sessionOf(maker)?.name) ?? null
  switch (ref.kind) {
    case 'terminal': {
      const project = facts.projectOf(host, ref.path)
      const terminal = facts.terminalOf(ref)
      const state = terminalState(terminal)
      const message = terminal?.report?.message ?? null
      return {
        name: terminalName(terminal, project),
        apart: ref.pterm === undefined ? 'terminal' : `terminal ${String(ref.pterm)}`,
        icon: { kind: 'terminal' },
        ...(state === null ? {} : { state }),
        owner,
        facts: [...(message === null ? [] : [message]), 'Terminal', project, ...there]
      }
    }
    case 'file': {
      const folder = folderIn(ref.root, ref.path)
      const changes = facts.changesOf(ref)
      const loose = facts.loosePathOf(ref)
      return {
        name: nameOf(ref.path),
        icon: { kind: 'file' },
        owner,
        facts: [
          ...(facts.isUnsaved(ref) ? ['Not saved'] : []),
          ...(loose === null ? [facts.projectOf(host, ref.root), ...(folder === '' ? [] : [folder])] : [loose]),
          ...there,
          ...(changes === null ? [] : [changes])
        ]
      }
    }
    case 'files':
      return { name: 'Files', icon: { kind: 'files' }, owner, facts: [facts.projectOf(host, ref.root), ...there] }
    case 'project': {
      const project = facts.projectAt(host, ref.path)
      if (project === undefined) return undefined
      return { name: project.name, apart: 'project', icon: { kind: 'project', project: project.kind }, owner, facts: [...there, ref.path] }
    }
    case 'settings':
      return { name: 'Settings', icon: { kind: 'settings' }, owner, facts: [] }
    case 'artifact':
      return {
        name: facts.artifactOf(ref)?.title ?? 'Artifact',
        icon: { kind: 'artifact' },
        owner,
        facts: ['Artifact', ...there],
        ...(facts.isPublic(ref) && { isPublic: true })
      }
    case 'browser': {
      const page = ref.page === undefined ? undefined : facts.pageOf(ref.page)
      return {
        name: page?.title || page?.url || (ref.page === undefined ? 'Browser' : 'New page'),
        icon: { kind: 'page', picture: page?.icon ?? null },
        owner,
        facts: ['Web page', ...(page?.sharedWith == null ? [] : [`Shared with ${page.sharedWith.name}`])]
      }
    }
    case 'plugin': {
      const plugin = facts.pluginOf(host, ref.plugin)
      const tab = plugin?.tabs[ref.tab]
      if (plugin === undefined || tab === undefined) return undefined
      return { name: ref.title ?? tab.title, apart: `${plugin.name} page`, icon: { kind: 'plugin', picture: plugin.icon }, owner, facts: [plugin.name, ...there] }
    }
    case 'plugin-pages': {
      const plugin = facts.pluginOf(LOCAL_HOST_KEY, ref.plugin)
      if (plugin === undefined) return undefined
      const page = frontPluginPage(ref)
      const title = page === null ? undefined : (page.title ?? plugin.tabs[page.tab]?.title)
      return { name: title ?? plugin.name, apart: `${plugin.name} page`, icon: { kind: 'plugin', picture: plugin.icon }, owner, facts: [plugin.name] }
    }
  }
}
