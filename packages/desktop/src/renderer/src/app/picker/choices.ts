import {
  LOCAL_HOST_KEY,
  paneId,
  rankPaths,
  resolveBrowserAddress,
  type ArtifactRef,
  type PanelRef,
  type PathMatch,
  type SessionRef
} from '@floti/core/types'
import { wholePath } from '@floti/core/chat'
import type { PanelIcon, PickerItem, PickerSection } from '@floti/ui'
import { isWhole, joinRoot, parentOf, relativeTo } from '../files/paths'
import type { TerminalRow } from '../plainTerminals'

/** What pressing a row of the picker does. */
export type PickerTarget =
  | { to: 'panel'; ref: PanelRef }
  /** A terminal, by its row in the sidebar: one with no panel yet has no other name. */
  | { to: 'terminal'; row: string }
  | { to: 'new'; what: 'session' | 'terminal' | 'page' }
  | { to: 'address'; url: string }

export interface PickerChoice extends PickerItem {
  /** Where its kind stands where nothing else decides. */
  order: number
  target: PickerTarget
}

/** A folder Floti knows on the host, and what its project is called. */
export interface PickerProject {
  path: string
  name: string
}

/** What the window has that a panel can show, all of it on the host of the arrangement on show. */
export interface PickerWindow {
  host: string
  sessions: ReadonlyArray<{ ref: SessionRef; name: string; icon: PanelIcon; project: string }>
  terminals: readonly TerminalRow[]
  artifacts: ReadonlyArray<{ ref: ArtifactRef; title: string; from: string | null }>
  pages: ReadonlyArray<{ id: number; title: string; url: string; icon: string | null }>
  projects: readonly PickerProject[]
  /** The project what is in front is about, whose files are searched, or null while the host has none. */
  project: PickerProject | null
  /** The files of that project, or null while they are not read. */
  files: readonly string[] | null
  /** The folder a new terminal opens in, or null where there is none. */
  folder: string | null
  /** The panels last in front, the latest first. */
  recent: readonly PanelRef[]
  /** The panel in focus, which nothing is opened beside itself, or null. */
  inFocus: string | null
  /** The panels on show already, by their ids. */
  onShow: ReadonlySet<string>
  folderName: (path: string) => string
}

/** The kinds, in the order they stand in where nothing else decides. */
const ORDER = ['Session', 'Terminal', 'Artifact', 'Web page', 'Files', 'New', 'File'] as const
type Kind = (typeof ORDER)[number]

const choice = (kind: Kind, item: Omit<PickerChoice, 'kind' | 'order'>): PickerChoice => ({ kind, order: ORDER.indexOf(kind), ...item })
const panel = (kind: Kind, ref: PanelRef, item: Omit<PickerChoice, 'kind' | 'order' | 'id' | 'target'>): PickerChoice =>
  choice(kind, { id: paneId(ref), target: { to: 'panel', ref }, ...item })

const onHost = (host: string): { host?: string } => (host === LOCAL_HOST_KEY ? {} : { host })

type FileRef = Extract<PanelRef, { kind: 'file' }>

function fileChoice(ref: FileRef, hits?: readonly number[]): PickerChoice {
  const rel = relativeTo(ref.root, ref.path)
  const at = rel.lastIndexOf('/') + 1
  return panel('File', ref, {
    name: rel.slice(at),
    icon: { kind: 'file' },
    detail: rel.slice(0, Math.max(0, at - 1)),
    isPath: true,
    ...(hits === undefined ? {} : { hits: hits.filter((hit) => hit >= at).map((hit) => hit - at) })
  })
}

/** The file a whole path names, typed or pasted with the quotes Explorer puts round one, or null. */
function typedFile(typed: string, { host, projects, folder: here }: PickerWindow): PickerChoice | null {
  const text = typed.trim().replace(/^"(.*)"$/, '$1')
  if (!isWhole(text) || /[\\/]$/.test(text)) return null
  // On Windows it is part of a path, which the project's files are searched for.
  if (/^\/[^/]/.test(text) && /^[a-z]:/i.test(here ?? projects[0]?.path ?? '')) return null
  const path = wholePath(text, text)
  const at = path.toLowerCase()
  const root = projects
    .map((project) => project.path)
    .filter((folder) => at.startsWith(joinRoot(folder, '').toLowerCase()))
    .reduce((most, folder) => (folder.length > most.length ? folder : most), '')
  const folder = parentOf(path)
  return { ...fileChoice({ kind: 'file', root: root === '' ? folder : root, path, ...onHost(host) }), detail: folder }
}

/** What can be started or opened anew. */
function newChoices({ folder, folderName }: PickerWindow): PickerChoice[] {
  const inFolder = folder === null ? undefined : folderName(folder)
  return [
    choice('New', { id: 'new:terminal', name: 'Terminal', icon: { kind: 'terminal' }, detail: inFolder, ...(folder === null ? { unavailable: 'No folder to open it in' } : {}), target: { to: 'new', what: 'terminal' } }),
    choice('New', { id: 'new:session', name: 'Session', icon: { kind: 'session', backend: null }, detail: inFolder, target: { to: 'new', what: 'session' } }),
    choice('New', { id: 'new:page', name: 'Web page', icon: { kind: 'page', picture: null }, target: { to: 'new', what: 'page' } })
  ]
}

const filesRef = (host: string, { path }: PickerProject): PanelRef => ({ kind: 'files', root: path, ...onHost(host) })

/** The tree of the project in front. Its name says what it is. */
const ownFiles = ({ host, project }: PickerWindow): PickerChoice[] =>
  project === null ? [] : [{ ...panel('Files', filesRef(host, project), { name: 'Files', icon: { kind: 'files' }, detail: project.name }), kind: '' }]

/** Everything with a name but the project's files, each once. */
function namedChoices(window: PickerWindow): PickerChoice[] {
  return [
    ...window.sessions.map(({ ref, name, icon, project: detail }) => panel('Session', ref, { name, icon, detail })),
    ...window.terminals.map(({ id, name, folder }) =>
      choice('Terminal', { id, name, icon: { kind: 'terminal' }, detail: window.folderName(folder), target: { to: 'terminal', row: id } })
    ),
    ...window.artifacts.map(({ ref, title, from }) => panel('Artifact', ref, { name: title, icon: { kind: 'artifact' }, detail: from ?? undefined })),
    ...window.pages.map(({ id, title, url, icon }) =>
      panel('Web page', { kind: 'browser', page: id }, { name: title === '' ? url : title, icon: { kind: 'page', picture: icon }, detail: url, isPath: true })
    ),
    ...ownFiles(window),
    ...newChoices(window)
  ]
}

/** How well a name fits what is typed, and where: its start, a word's start, or anywhere in it. */
function fit(name: string, typed: string): { tier: number; at: number } | null {
  const text = name.toLowerCase()
  if (text.startsWith(typed)) return { tier: 4, at: 0 }
  for (let at = text.indexOf(typed); at !== -1; at = text.indexOf(typed, at + 1))
    if (!/[\p{L}\p{N}]/u.test(text[at - 1] ?? ' ')) return { tier: 3, at }
  const at = text.indexOf(typed)
  return at === -1 ? null : { tier: 2, at }
}

/** An address that can be nothing else goes first; one that may be a file's name goes under what starts with it. */
const isPlainlyAddress = (typed: string): boolean => /^https?:|^localhost(?:[:/]|$)|:\d+(?:[/?#]|$)|^\d{1,5}$/i.test(typed)

const RECENT = 8
const FOUND = 50

/** The last ranking: the window is drawn far more often than somebody types, and a project may have tens of thousands of files. */
let ranked: { typed: string; files: readonly string[]; matches: PathMatch[] } | null = null
function rankedFiles(typed: string, files: readonly string[]): PathMatch[] {
  if (ranked === null || ranked.typed !== typed || ranked.files !== files) ranked = { typed, files, matches: rankPaths(typed, files, FOUND) }
  return ranked.matches
}

/** What the picker shows for what is typed: what was in front last and what can be started, or everything that fits, the best first. */
export function findChoices(typed: string, window: PickerWindow): PickerSection<PickerChoice>[] {
  const { host, project, recent } = window
  const named = namedChoices(window)
  const byId = new Map(named.map((each) => [each.id, each]))
  const recentIds = recent.map(paneId)
  // A file stays findable after the project in front changes, for as long as it is one of the last.
  const files = recent.filter((ref) => ref.kind === 'file').map((ref) => fileChoice(ref))
  for (const file of files) byId.set(file.id, file)

  const query = typed.trim().toLowerCase()
  if (query === '') {
    const last = recentIds.flatMap((id) => (window.onShow.has(id) ? [] : (byId.get(id) ?? [])))
    return [
      { label: 'Recent', items: last.filter(({ icon }) => icon.kind !== 'files').slice(0, RECENT) },
      { label: 'New', items: [...newChoices(window), ...ownFiles(window)].map((each) => ({ ...each, kind: '' })) }
    ]
  }

  const seen = new Set<string>()
  const found: Array<{ item: PickerChoice; tier: number }> = []
  const add = (item: PickerChoice, tier: number): void => {
    if (seen.has(item.id) || item.id === window.inFocus) return
    seen.add(item.id)
    found.push({ item, tier })
  }
  const addNamed = (item: PickerChoice): void => {
    const its = fit(item.name, query)
    if (its !== null) add({ ...item, hits: Array.from(query, (_, index) => its.at + index) }, its.tier)
  }
  named.forEach(addNamed)
  files.forEach(addNamed)
  // Every project has a tree, so those go under what is in the one in front.
  for (const each of window.projects)
    addNamed({ ...panel('Files', filesRef(host, each), { name: each.name, icon: { kind: 'files' } }), order: ORDER.length })
  if (project !== null)
    for (const { path, hits } of rankedFiles(typed, window.files ?? [])) {
      const item = fileChoice({ kind: 'file', root: project.path, path: joinRoot(project.path, path), ...onHost(host) }, hits)
      add(item, fit(item.name, query)?.tier ?? 1)
    }
  const whole = typedFile(typed, window)
  if (whole !== null) add(whole, 5)
  const { url } = resolveBrowserAddress(typed, 'off')
  if (url !== null && whole === null)
    add(
      choice('Web page', { id: 'address', name: url, icon: { kind: 'page', picture: null }, target: { to: 'address', url } }),
      isPlainlyAddress(typed.trim()) && !/^\d+$/.test(typed.trim()) ? 5 : 3.5
    )

  const lastOf = new Map(recentIds.map((id, at) => [id, at]))
  const last = ({ id }: PickerChoice): number => lastOf.get(id) ?? recentIds.length
  // The sort is stable, so files that are alike stay as they were ranked.
  found.sort((a, b) => b.tier - a.tier || last(a.item) - last(b.item) || a.item.order - b.item.order)
  return [{ label: null, items: found.slice(0, FOUND).map(({ item }) => item) }]
}
