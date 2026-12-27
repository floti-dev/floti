import { LOCAL_HOST_KEY, paneId } from '@floti/core/types'
import type { PageRef } from '../arrangements'
import { forgetAgentDraft, moveAgentDraft, type AgentOutcome } from './useAgentDraft'
import { restoreAgent } from './useAgentToast'

/** An agent's page on `host`. */
export const agentRefOn = (name: string, host: string): PageRef =>
  host === LOCAL_HOST_KEY ? { kind: 'agent', name } : { kind: 'agent', name, host }

/** What an agent page's outcome acts on in the window. */
export interface AgentOutcomeWindow {
  /** Shows `to` where page `from` is on show, or nothing for null. */
  replacePage: (from: string, to: PageRef | null) => void
  markDocDirty: (key: string, dirty: boolean) => void
  raise: (title: string, detail: string | null, undo: () => Promise<string | null>) => void
}

/**
 * What agent page `id`, on `host`, coming to `outcome` does to what is shown,
 * and the toast it leaves. A save that gives the page a new name (a new
 * agent's first, a rename, a Save mine that renames) moves it to that
 * name and carries the page's state with it, so what was typed while the
 * save was on its way stays.
 */
export const agentOutcomeIn =
  (window: AgentOutcomeWindow, id: string, host: string) =>
  (outcome: AgentOutcome): void => {
    const { replacePage, markDocDirty, raise } = window
    const leave = (key: string): void => {
      forgetAgentDraft(key)
      markDocDirty(key, false)
    }
    /** The page, and its state, under `name` now. */
    const moveTo = (name: string): PageRef => {
      const ref = agentRefOn(name, host)
      moveAgentDraft(id, paneId(ref))
      markDocDirty(id, false)
      replacePage(id, ref)
      return ref
    }
    /** An Undo that puts `from` back where the page now under `ref` is. */
    const undoRename = (ref: PageRef, from: string): (() => Promise<string | null>) =>
      restoreAgent(host, from, () => {
        leave(paneId(ref))
        replacePage(paneId(ref), agentRefOn(from, host))
      })

    switch (outcome.kind) {
      case 'saved':
        return
      case 'created':
        moveTo(outcome.name)
        return
      case 'renamed': {
        const renamed = moveTo(outcome.name)
        raise(`Renamed ${outcome.from} to ${outcome.name}`, null, undoRename(renamed, outcome.from))
        return
      }
      case 'savedOver': {
        // Undo of a save that moved the file puts it back under its old name;
        // of one that made it anew, removes it, and the page then closes as gone.
        const moved = outcome.from === null ? null : moveTo(outcome.name)
        const undo =
          moved !== null && outcome.moved && outcome.from !== null
            ? undoRename(moved, outcome.from)
            : restoreAgent(host, outcome.name)
        raise(`Saved over the change made at ${outcome.at}`, null, undo)
        return
      }
      case 'deleted':
        leave(id)
        replacePage(id, null)
        raise(`Deleted ${outcome.name}`, null, restoreAgent(host, outcome.name))
        return
      case 'reloaded':
        raise(`Reloaded ${outcome.name}.md`, null, () => {
          outcome.undo()
          return Promise.resolve(null)
        })
        return
      case 'gone':
        leave(id)
        replacePage(id, null)
        return
    }
  }
