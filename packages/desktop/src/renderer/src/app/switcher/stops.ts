import { mostPressingState, paneId, panelsOf, placeRects, tabsOf, type Arrangement, type PanelRef, type UrgentState } from '@floti/core/types'
import type { PanelSubject, SidebarGroup, SidebarSession, SwitcherPanel, SwitcherTile } from '@floti/ui'
import { groupKey } from '../arrangements'
import { shortAge } from '../sessionView'
import { needsUser } from '../sidebar/sessionRows'

/**
 * The groups and sessions a person goes between with no sidebar: the order the
 * session keys go through them in, and the tiles of the switcher.
 */

/** A group, or a running session that is in none. */
export type Stop = {
  /** Its arrangement's key (`arrangements.ts`). */
  key: string
  host: string
  id: string
  /** The sessions it has, by their panels' ids: of a session itself alone. */
  sessions: readonly string[]
} & ({ kind: 'group'; row: SidebarGroup } | { kind: 'session'; row: SidebarSession })

/**
 * Every stop in the sidebar's own order, from the rows it draws. A session
 * that another started, one that ended, a terminal and what is on a computer
 * that cannot be reached are none.
 */
export function stopsOf(
  groups: readonly SidebarGroup[],
  sessions: readonly SidebarSession[],
  sessionsIn: (host: string, group: string) => readonly string[],
  isChild: (session: SidebarSession) => boolean
): Stop[] {
  const own = groups.filter(({ loose }) => loose !== true).map((row) => ({ row, inside: sessionsIn(row.host, row.id) }))
  const grouped = new Set(own.flatMap(({ inside }) => inside))
  return [
    ...own.flatMap(({ row, inside }): Stop[] =>
      row.away ? [] : [{ kind: 'group', key: groupKey(row.host, row.id), host: row.host, id: row.id, sessions: inside, row }]
    ),
    ...sessions.flatMap((row): Stop[] =>
      row.kind !== 'agent' || row.outside || row.ended || row.away || grouped.has(row.id) || isChild(row)
        ? []
        : [{ kind: 'session', key: row.id, host: row.host, id: row.id, sessions: [row.id], row }]
    )
  ]
}

/** What is on show: its arrangement's key, whether that is a group's, and the panel in focus. */
export interface OnShow {
  shown: string | null
  inFocus: string | null
}

/**
 * The stop somebody is at. In a session's arrangement it is the session in
 * focus, as another may stand beside it, and of a session shown by itself
 * that is in a group, the group.
 */
export function stopAt(stops: readonly Stop[], { shown, inFocus }: OnShow): Stop | undefined {
  const at = stops.find(({ key }) => key === shown)
  if (at?.kind === 'group') return at
  return (
    stops.find(({ kind, key }) => kind === 'session' && key === inFocus) ??
    at ??
    stops.find(({ sessions }) => sessions.some((id) => id === inFocus || id === shown))
  )
}

/** The stop a step from `at`, round at the ends. From nowhere it is the first, or the last. */
export function stopBeside(stops: readonly Stop[], at: Stop | undefined, step: 1 | -1): Stop | undefined {
  if (at === undefined) return stops.at(step === 1 ? 0 : -1)
  return stops[(stops.indexOf(at) + step + stops.length) % stops.length]
}

/** What the switcher knows of the stops. */
export interface StopFacts {
  now: number
  /** The arrangement on show, by its key, or null while a page is over it. */
  here: string | null
  /** When a stop was used last, or null where that is not known. */
  usedAt: (stop: Stop) => number | null
  /** Its panels as they stand, or would once it is opened. */
  arrangementOf: (stop: Stop) => Arrangement
  /** Undefined while the window does not have what a panel shows. */
  subjectOf: (ref: PanelRef) => PanelSubject | undefined
  sessionOf: (id: string) => SidebarSession | undefined
}

/** A tile with what it is found by and what it stands for. */
export interface StopTile extends SwitcherTile {
  stop: Stop
  usedAt: number | null
  /** Every panel in it, each tab too, with the panel of the plan it is in. */
  names: ReadonlyArray<Omit<SwitcherPanel, 'rect'> & { front: string }>
}

const WORDS: ReadonlyArray<readonly [string, readonly (UrgentState | null)[]]> = [
  ['error', ['error']],
  ['working', ['busy']],
  ['waiting', ['pending']],
  ['idle', ['idle', 'running', null]]
]

/** A state as the status bar counts it: one that says nothing is idle. */
const wordOf = (state: UrgentState | null): string | undefined => WORDS.find(([, states]) => states.includes(state))?.[0]

const capital = (word: string): string => word.charAt(0).toUpperCase() + word.slice(1)

function tileOf(stop: Stop, facts: StopFacts): StopTile {
  const arrangement = facts.arrangementOf(stop)
  const sessions = stop.sessions.flatMap((id) => facts.sessionOf(id) ?? []).filter(({ ended }) => !ended)
  const states = sessions.map((row) => (needsUser(row) ? 'waiting' : row.state))
  const needing = states.filter((state) => state === 'waiting').length
  const rects = placeRects(arrangement.tiled.root)
  const saidOf = (ref: PanelRef): Omit<SwitcherPanel, 'rect'> => {
    const subject = facts.subjectOf(ref)
    return { id: paneId(ref), name: subject?.name ?? '', icon: subject?.icon ?? null, state: subject?.state }
  }
  const panels = arrangement.tiled.places.flatMap(({ id: place, ref }): SwitcherPanel[] => {
    const rect = rects.get(place)
    return rect === undefined ? [] : [{ ...saidOf(ref), rect }]
  })
  const { name, computer } = stop.row
  const doing =
    stop.kind === 'group'
      ? WORDS.flatMap(([word]) => {
          const count = states.filter((state) => state !== 'waiting' && wordOf(state) === word).length
          return count === 0 ? [] : [`${String(count)} ${word}`]
        })
      : needing > 0
        ? [stop.row.project]
        : [capital(wordOf(stop.row.state) ?? ''), stop.row.project]
  const usedAt = facts.usedAt(stop)
  return {
    stop,
    key: stop.key,
    name,
    state: states.length === 0 ? undefined : mostPressingState(states),
    needing,
    isGroup: stop.kind === 'group',
    isHere: stop.key === facts.here,
    age: usedAt === null ? null : shortAge(facts.now - usedAt),
    facts: [...doing, computer ?? ''].filter((fact) => fact !== ''),
    panels,
    found: null,
    usedAt,
    names: panelsOf(arrangement).map((ref) => {
      const said = saidOf(ref)
      const front = panels.find((panel) => tabsOf(arrangement, panel.id).some((tab) => paneId(tab) === said.id))?.id ?? said.id
      return { ...said, front }
    })
  }
}

/** The switcher's tiles: what needs the user, then what was used last, first. */
export function tilesOf(stops: readonly Stop[], facts: StopFacts): StopTile[] {
  const used = ({ isHere, usedAt }: StopTile): number => (isHere ? Infinity : (usedAt ?? 0))
  return stops
    .map((stop) => tileOf(stop, facts))
    .sort((a, b) => Number(b.needing > 0) - Number(a.needing > 0) || (used(a) === used(b) ? 0 : used(b) - used(a)))
}

/** The tiles with what is typed in their name, or in that of a panel of theirs, which is then the one found. */
export function tilesNamed(tiles: readonly StopTile[], typed: string): readonly StopTile[] {
  const words = typed.trim().toLowerCase().split(/\s+/).filter(Boolean)
  if (words.length === 0) return tiles
  const has = (name: string): boolean => words.every((word) => name.toLowerCase().includes(word))
  return tiles.flatMap((tile) => {
    if (has(tile.name)) return [tile]
    const found = tile.names.find(({ name }) => has(name))
    if (found === undefined) return []
    // A tab behind another is found in the panel it is a tab of, which then goes by it.
    const { front, ...said } = found
    const panels = tile.panels.map((panel) => (panel.id === front ? { ...said, rect: panel.rect } : panel))
    return [{ ...tile, panels, found: { id: said.id, name: said.name } }]
  })
}

/** The one used before what is on show, which the switcher starts at: twice in a row it goes between two. */
export function usedBefore(tiles: readonly StopTile[]): string | null {
  const others = tiles.filter(({ isHere }) => !isHere)
  const last = others.reduce<StopTile | undefined>((best, each) => (best === undefined || (each.usedAt ?? 0) > (best.usedAt ?? 0) ? each : best), undefined)
  return (last ?? tiles[0])?.key ?? null
}
