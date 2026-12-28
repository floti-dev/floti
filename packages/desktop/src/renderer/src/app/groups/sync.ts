import { marksOf, paneId, panelIdOf, panelsOf, replaceSessions, settleListed, type Arrangement, type SessionRef } from '@floti/core/types'
import type { PanelShows } from '../../../../shared/host/protocol'
import { showsOf, type HostFacts, type PanelHere } from './listed'

/** What this window did with a group's panels that its host has yet to say back. */
export interface GroupMemory {
  /** The host's panels that were in the arrangement, by their id, each as the panel it was. */
  seen: ReadonlyMap<number, string>
  /** Closed here, and on their way out of the host's list. */
  closing: ReadonlySet<number>
  /** What the host was asked to add or keep, by `askKey`: asked once, whatever it answers. */
  asked: ReadonlySet<string>
}

export const NO_MEMORY: GroupMemory = { seen: new Map(), closing: new Set(), asked: new Set() }

export type GroupAsk =
  | { ask: 'add'; shows: PanelShows; maker: SessionRef | null; kept: boolean }
  | { ask: 'keep'; panel: number }
  | { ask: 'remove'; panel: number }

export const askKey = (ask: GroupAsk): string => JSON.stringify(ask.ask === 'add' ? ['add', ask.shows] : [ask.ask, ask.panel])

export interface Synced {
  arrangement: Arrangement
  memory: GroupMemory
  asks: GroupAsk[]
}

/** The arrangement with each session that went on in another row, as after a restore, where it stood in the one before. */
function takenUpBy(arrangement: Arrangement, here: readonly PanelHere[], { seen }: GroupMemory, host: string): Arrangement {
  const pairs = here.flatMap(({ panel, ref }): Array<[number, number]> => {
    if (ref.kind !== 'session' || panelIdOf(arrangement, ref) !== null) return []
    const before = panelsOf(arrangement).find((each) => paneId(each) === seen.get(panel))
    return before?.kind === 'session' ? [[before.id, ref.id]] : []
  })
  return pairs.length === 0 ? arrangement : replaceSessions(arrangement, new Map(pairs), host)
}

/**
 * A group's arrangement and its host's list brought together: what another
 * device opened or closed is done here, and what was opened, kept or closed
 * here is what the host is asked for.
 */
export function syncGroup(
  before: Arrangement,
  here: readonly PanelHere[],
  memory: GroupMemory,
  facts: Pick<HostFacts, 'host' | 'sessions'>
): Synced {
  const arrangement = takenUpBy(before, here, memory, facts.host)
  const listed = new Set(here.map(({ panel }) => panel))
  // One whose session was taken up by another row is a new panel here, not one that was closed.
  const isClosed = ({ panel, ref }: PanelHere): boolean =>
    memory.seen.get(panel) === paneId(ref) && panelIdOf(arrangement, ref) === null
  const closed = here
    .filter((each) => !memory.closing.has(each.panel) && isClosed(each))
    // A session before what is of it, so that another device sees it leave and not what it has close.
    .sort((a, b) => Number(b.ref.kind === 'session') - Number(a.ref.kind === 'session'))
    .map(({ panel }) => panel)
  const closing = new Set([...memory.closing, ...closed].filter((panel) => listed.has(panel)))

  const standing = here.filter(({ panel }) => !closing.has(panel))
  const settled = settleListed(arrangement, standing)

  const asks: GroupAsk[] = closed.map((panel) => ({ ask: 'remove', panel }))
  for (const { panel, ref, kept } of standing) {
    const id = panelIdOf(settled, ref)
    if (!kept && id !== null && !marksOf(settled, id).spot) asks.push({ ask: 'keep', panel })
  }
  for (const ref of panelsOf(settled)) {
    const { listed: isListed, spot, maker } = marksOf(settled, paneId(ref))
    const shows = isListed ? null : showsOf(ref, facts)
    if (shows !== null) asks.push({ ask: 'add', shows, maker, kept: !spot })
  }
  return {
    arrangement: settled,
    memory: {
      // Those there before this change: one that only comes in with it is not closed while it is on its way.
      seen: new Map(standing.flatMap(({ panel, ref }) => (panelIdOf(arrangement, ref) === null ? [] : [[panel, paneId(ref)] as const]))),
      closing,
      // What is no longer wanted may be asked for again another time.
      asked: new Set(asks.map(askKey))
    },
    asks: asks.filter((each) => !memory.asked.has(askKey(each)))
  }
}

/** The memory once the host refused to take a panel away: it is there, and is shown again. */
export function removalRefused(memory: GroupMemory, panel: number): GroupMemory {
  return {
    ...memory,
    seen: new Map([...memory.seen].filter(([id]) => id !== panel)),
    closing: new Set([...memory.closing].filter((id) => id !== panel))
  }
}
