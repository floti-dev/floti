import { useEffect, useLayoutEffect, useState } from 'react'
import { flushSync } from 'react-dom'
import { LOCAL_HOST_KEY, paneId, sessionLabel, type AppSettings, type ArtifactRef, type PanelRef, type SessionRecord, type SessionRef } from '@floti/core/types'
import { desktop } from '../bridge'
import { groupThreads, type GroupLists, type Groups } from '../groups/useGroups'
import { WINDOW_STARTING, type DesktopCall, type DesktopToolHandlers, type DesktopToolResult } from '../host/desktopTools'
import type { AgentToastState } from '../agents/useAgentToast'
import { panelSubject, type PanelFacts } from '../panels/panelSubject'
import type { PanelWindows } from '../panels/usePanelWindows'
import type { ArrangementsState } from '../useArrangements'
import type { BrowserPanesState } from '../useBrowsers'
import type { Closing } from '../useClosing'
import { arrangeForAgent, panelsForAgent, type ArrangeWindow } from './arrange'
import { refused } from './describe'
import { pluginPage, type Here, type OpenablePlugin } from './plan'
import type { Step } from './steps'

/** The parts of the app that the tools act through: what the user's own clicks and keys call. */
export interface ArrangingDeps {
  arrangements: Pick<ArrangementsState, 'now' | 'known' | 'kin' | 'change'>
  groups: Pick<Groups, 'inside' | 'isSynced'>
  lists: GroupLists
  closing: Pick<Closing, 'letGo'>
  browsers: Pick<BrowserPanesState, 'open' | 'close' | 'availability' | 'views'>
  windows: Pick<PanelWindows, 'floatQuietly' | 'inFrontNow' | 'raise'>
  facts: PanelFacts
  sessionOf: (ref: { id: number; host: string }) => SessionRecord | undefined
  /** What a host's sessions are called, but those another started. */
  sessionNames: (host: string) => readonly string[]
  /** A session and those it was started by that run, nearest first. */
  lineOf: (host: string, session: number) => SessionRef[]
  hasArtifact: (ref: ArtifactRef) => boolean
  /** A number no terminal's panel has. */
  nextTerminal: () => number
  /** A plugin of a host that is on, by its id. */
  pluginOf: (host: string, id: string) => OpenablePlugin | undefined
  settings: Pick<AppSettings, 'browserReach' | 'browserMcpLocalOnly'>
  keyboardToPanel: () => void
  raiseToast: AgentToastState['raise']
  setOpening: (isOpening: boolean) => void
  setClosed: (change: (refs: readonly PanelRef[]) => readonly PanelRef[]) => void
  /** A file was opened as a file, not on what was changed in it. */
  showFile: (host: string, path: string) => void
}

/** How long what a host was asked for may take to come back in its lists. */
const PATIENCE_MS = 10_000

export interface AgentArranging {
  /** `desktop_panels` and `desktop_arrange`. The same ones for as long as the window is open. */
  handlers: DesktopToolHandlers
  follow: (deps: ArrangingDeps) => void
  /** Says that the window was drawn. */
  drawn: () => void
}

function createAgentArranging(): AgentArranging {
  let latest: ArrangingDeps | null = null
  const deps = (): ArrangingDeps => latest!
  const waiting = new Set<() => void>()
  /** Calls run one after another: each is judged by what the one before it left. */
  let last: Promise<unknown> = Promise.resolve()
  const numbers = new Map<string, number>()
  const numberOf = (id: string): number => {
    const number = numbers.get(id) ?? numbers.size + 1
    numbers.set(id, number)
    return number
  }

  /** The terminals opened, by the step that did: a call's steps are planned several times over. */
  const terminals = new WeakMap<Step, number>()
  const terminalFor = (step: Step): number => {
    const number = terminals.get(step) ?? deps().nextTerminal()
    terminals.set(step, number)
    return number
  }

  const here = (host: string, session: number): Here => {
    const { arrangements, groups, lists, sessionOf, lineOf, hasArtifact, browsers, windows, settings } = deps()
    const known = lists.known.get(host)
    return {
      host,
      line: lineOf(host, session),
      window: arrangements.now(),
      groups:
        known?.groups.map(({ id, name }) => ({
          id,
          name,
          arrangement: groups.inside(host, id).arrangement,
          threads: groupThreads(known.panels, id)
        })) ?? null,
      session: (id) => {
        const record = sessionOf({ id, host })
        return record && { name: sessionLabel(record), thread: record.thread, line: lineOf(host, id) }
      },
      known: arrangements.known,
      kin: arrangements.kin,
      sessionNames: deps().sessionNames(host),
      hasArtifact: (artifact) => hasArtifact({ kind: 'artifact', artifact, ...(host === LOCAL_HOST_KEY ? {} : { host }) }),
      terminalFor,
      pluginPage: (named) => pluginPage(host, named, (id) => deps().pluginOf(host, id)),
      hasPage: (page) => browsers.views.has(page),
      inFront: windows.inFrontNow()?.panel ?? null,
      noPages: browsers.availability.available ? null : 'Floti opens no web pages here: the browser is off',
      reach: settings,
      numberOf
    }
  }

  const window: ArrangeWindow = {
    here,
    change: (op) => flushSync(() => deps().arrangements.change(op)),
    until: (met) =>
      new Promise((resolve) => {
        const end = (isMet: boolean): void => {
          clearTimeout(bound)
          waiting.delete(look)
          resolve(isMet)
        }
        const look = (): void => {
          if (met()) end(true)
        }
        const bound = setTimeout(end, PATIENCE_MS, false)
        waiting.add(look)
        look()
      }),
    isSynced: (host, group) => deps().groups.isSynced(host, group),
    keysRest: () => desktop.invoke('window:keysRest'),
    openPage: async (url) => (await deps().browsers.open({ url, project: null, forAgent: true }))?.id ?? 'Floti could not open the web page.',
    closePage: (page) => deps().browsers.close(page),
    opening: (isOpening) => deps().setOpening(isOpening),
    float: (ids, commit) => deps().windows.floatQuietly(ids, commit),
    goTo: (panel) => (panel === null ? deps().keyboardToPanel() : deps().windows.raise(panel)),
    sessionName: (host, id) => {
      const record = deps().sessionOf({ id, host })
      return record === undefined ? `Session ${String(id)}` : sessionLabel(record)
    },
    raise: (title, detail, undo, gone) => deps().raiseToast(title, detail, undo, gone),
    openedFile: (host, path) => deps().showFile(host, path),
    keepClosed: (refs) => deps().setClosed((closed) => [...closed, ...refs]),
    letGo: (refs) => {
      if (refs.length === 0) return
      deps().setClosed((closed) => closed.filter((ref) => !refs.includes(ref)))
      const { all } = deps().arrangements.now()
      const held = new Set([...all.values()].flatMap(({ arrangement }) => Object.keys(arrangement.marks)))
      for (const ref of refs) if (!held.has(paneId(ref))) deps().closing.letGo(ref)
    },
    titleOf: (ref) => {
      if (ref.kind === 'terminal') return ref.pterm === undefined ? 'Terminal' : `Terminal ${String(ref.pterm)}`
      return panelSubject(ref, null, deps().facts)?.name ?? ref.kind
    },
    sessionTitle: (host, id) => {
      const record = deps().sessionOf({ id, host })
      return (record === undefined ? null : titleForAgents(record)) ?? `Session ${String(id)}`
    },
    addressOf: (page) => deps().facts.pageOf(page)?.url,
    hostName: (host) => deps().facts.hostName(host)
  }

  const answered =
    (tool: (call: DesktopCall, window: ArrangeWindow) => Promise<DesktopToolResult>) =>
    (call: DesktopCall): Promise<DesktopToolResult> => {
      const run = last.then(() => (latest === null ? refused(WINDOW_STARTING) : tool(call, window)))
      last = run.catch(() => undefined)
      return run
    }

  return {
    handlers: {
      // It changes nothing, so it waits for nothing.
      desktop_panels: (call) => (latest === null ? Promise.resolve(refused(WINDOW_STARTING)) : panelsForAgent(call, window)),
      desktop_arrange: answered(arrangeForAgent)
    },
    follow: (next) => {
      latest = next
    },
    drawn: () => {
      for (const look of [...waiting]) look()
    }
  }
}

/**
 * The name of a session that an agent may be told, or null. A session resumed
 * from History may be named after what was first typed into it, and its record
 * does not say so, so its bare name counts only for a child, which its parent
 * named, and where it is its folder's.
 */
function titleForAgents({ label, title, name, parentId, cwd }: SessionRecord): string | null {
  if (label) return label
  const isChild = parentId !== undefined && parentId !== null
  if (!isChild && title) return title
  return isChild || name === cwd.split(/[\\/]/).findLast((part) => part !== '') ? name : null
}

/** The tools' handlers, which are there before what they act through is (`useAgentArranging`). */
export const useArrangingTools = (): AgentArranging => useState(createAgentArranging)[0]

/** Has the tools act through the app as it is drawn now. After the groups' own hook, whose work a call waits on. */
export function useAgentArranging(tools: AgentArranging, deps: ArrangingDeps): void {
  useLayoutEffect(() => tools.follow(deps))
  useEffect(() => tools.drawn())
}
