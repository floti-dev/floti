import { LOCAL_HOST_KEY, pluginParamsProblem, type PanelRef, type PluginParams } from '@floti/core/types'
import { SETTINGS_SECTIONS, type SettingsSectionId } from '@floti/ui'
import type * as P from '../../../shared/host/protocol'
import type { AgentView } from './useAgentViews'
import { artifactRef } from './artifacts'
import type { DesktopCall, DesktopToolResult } from './host/desktopTools'

/**
 * `desktop_open`, as the window carries it out: what a session's agent asked
 * to show the user, beside that session, the keyboard left where it was.
 *
 * The host has already resolved and checked every path: it sends a
 * `DesktopOpen` naming the folder a path is read as part of and the path. So the
 * window only places what it is told. A file, a folder's tree, an artifact, a
 * project, a plugin's page and Settings open beside the caller in its reused spot, where the
 * next one the agent opens takes their place until the user keeps them. History
 * is a palette that takes the keyboard, so the user opens it, from a notice.
 *
 * For a caller that is not on show, nothing on show changes: what opens stands
 * in its arrangement, and the rest waits there (`useAgentViews`).
 *
 * The answer is the sentence the agent reads, then the same as JSON for
 * `floti desktop open --json`.
 */

/** What the window does for `desktop_open`, given by the app. */
export interface DesktopOpenWindow {
  /**
   * Opens `ref` beside `session` of `host`, in the arrangement that has it, in
   * its reused spot; the focus stays where it is.
   */
  openBeside(ref: PanelRef, host: string, session: number): void
  /** Shows `view` for `session` of `host`: now, or once that session is on show. */
  show(view: AgentView, host: string, session: number): void
  /** Whether what opens for `session` of `host` is seen at once. */
  isOnShow(host: string, session: number): boolean
}

/** Said after what opened for a session the user is not looking at. */
const WAITS = ' Your session is not on show, so the user sees it when they go to it.'

const said = (sentence: string, structured: Record<string, unknown>): DesktopToolResult => ({
  content: [
    { type: 'text', text: sentence },
    { type: 'text', text: JSON.stringify(structured) }
  ]
})

const refused = (sentence: string): DesktopToolResult => ({ content: [{ type: 'text', text: sentence }], isError: true })

const onHost = (host: string): { host?: string } => (host === LOCAL_HOST_KEY ? {} : { host })

/** The last part of a path, as a panel names it. */
const baseName = (path: string): string => path.split(/[\\/]/).filter((part) => part !== '').at(-1) ?? path

const SECTION_IDS: ReadonlySet<string> = new Set(SETTINGS_SECTIONS.map((section) => section.id))

/** What the host sent, if it is a `DesktopOpen` the window knows how to show. */
function targetOf(value: unknown): P.DesktopOpen | null {
  if (typeof value !== 'object' || value === null) return null
  const target = value as Record<string, unknown>
  const string = (key: string): boolean => typeof target[key] === 'string'
  switch (target.view) {
    case 'file':
      return string('root') &&
        string('path') &&
        (target.line === undefined || typeof target.line === 'number') &&
        (target.changes === undefined || typeof target.changes === 'boolean')
        ? (target as P.DesktopOpen)
        : null
    case 'folder':
      return string('root') && string('path') ? (target as P.DesktopOpen) : null
    case 'project':
      return string('path') ? (target as P.DesktopOpen) : null
    case 'history':
      return string('search') && (target.conversation === undefined || string('conversation')) ? (target as P.DesktopOpen) : null
    case 'settings':
      return target.section === undefined || (string('section') && SECTION_IDS.has(target.section as string))
        ? (target as P.DesktopOpen)
        : null
    case 'artifact':
      return string('id') && typeof target.version === 'number' ? (target as P.DesktopOpen) : null
    case 'plugin':
      return string('plugin') && string('tab') && string('title') && pluginParamsProblem(target.params) === null ? (target as P.DesktopOpen) : null
    default:
      return null
  }
}

/** Carries out one `desktop_open` call in the window, and answers what it did. */
export function openForAgent(call: DesktopCall, window: DesktopOpenWindow): Promise<DesktopToolResult> {
  return Promise.resolve().then(() => {
    const target = targetOf(call.arguments)
    if (target === null) return refused('Floti’s window could not read what to open. Nothing opened.')
    const waits = window.isOnShow(call.host, call.session) ? '' : WAITS
    const text = (sentence: string, structured: Record<string, unknown>): DesktopToolResult => said(sentence + waits, structured)
    const openBeside = (ref: PanelRef): void => window.openBeside(ref, call.host, call.session)
    const show = (view: AgentView): void => window.show(view, call.host, call.session)
    switch (target.view) {
      case 'file': {
        const ref: PanelRef = { kind: 'file', root: target.root, path: target.path, ...onHost(call.host) }
        if (target.line !== undefined) show({ view: 'line', host: call.host, path: target.path, line: target.line })
        openBeside(ref)
        if (target.changes === true) {
          show({ view: 'changes', host: call.host, path: target.path, session: call.session })
          return text(`Opened what your session and those below it changed in ${baseName(target.path)} beside your session.`, {
            opened: 'file',
            path: target.path,
            changes: true
          })
        }
        const at = target.line === undefined ? '' : `, at line ${String(target.line)}`
        return text(`Opened ${baseName(target.path)} beside your session${at}.`, {
          opened: 'file',
          path: target.path,
          ...(target.line === undefined ? {} : { line: target.line })
        })
      }
      case 'folder':
        show({ view: 'folder', host: call.host, root: target.root, path: target.path })
        openBeside({ kind: 'files', root: target.root, ...onHost(call.host) })
        return text(
          `Opened ${baseName(target.path)} in Files beside your session, on ${target.root}, with its changed files marked.`,
          { opened: 'folder', root: target.root, path: target.path }
        )
      case 'project':
        openBeside({ kind: 'project', path: target.path, ...onHost(call.host) })
        return text(`Opened the page of ${baseName(target.path)} beside your session.`, {
          opened: 'project',
          path: target.path
        })
      case 'history':
        if (target.conversation !== undefined) {
          show({ view: 'history', host: call.host, session: call.session, search: target.search, conversation: target.conversation })
          return text('Gave the user a notice whose Show opens that past session, to read.', { opened: 'history' })
        }
        show({ view: 'history', host: call.host, session: call.session, search: target.search })
        return text(
          `Gave the user a notice whose Show opens History${target.search === '' ? '' : `, searching for “${target.search}”`}.`,
          { opened: 'history', search: target.search }
        )
      case 'settings': {
        const section = target.section as SettingsSectionId | undefined
        if (section !== undefined) show({ view: 'section', section })
        openBeside({ kind: 'settings' })
        const label = SETTINGS_SECTIONS.find((each) => each.id === section)?.label
        return text(`Opened Settings${label === undefined ? '' : ` on ${label}`} beside your session.`, {
          opened: 'settings',
          ...(section === undefined ? {} : { section })
        })
      }
      case 'artifact': {
        const ref = artifactRef(call.host, target.id)
        show({ view: 'newest', ref })
        openBeside(ref)
        return text(`Opened version ${String(target.version)} of the artifact beside your session.`, {
          opened: 'artifact',
          id: target.id,
          version: target.version
        })
      }
      case 'plugin': {
        const { plugin, tab, params, title } = target
        openBeside({ kind: 'plugin', plugin, tab, params: params as PluginParams, title, ...onHost(call.host) })
        return text(`Opened ${title} beside your session.`, { opened: 'plugin', plugin, tab, params })
      }
    }
  })
}
