import { and, eq, max } from 'drizzle-orm'
import { ARRANGEMENT_FORMAT, GROUP_OWNER_PREFIX, LOOSE_OWNER, OPEN_BEFORE_OWNER, TABS_MAX, TRAIL_ADDRESS_MAX, TRAIL_MAX, type SavedArrangement } from '../layout/arrangement'
import { isSavedSplit, type SavedPaneLayout, type SavedPaneNode } from '../layout/panes'
import type { Store } from './db'
import { appSettings, arrangements } from './schema'
import { SettingsValidationError, validateSetting } from './settings'

/**
 * The arrangements this device keeps, one row for each session or group.
 *
 * Writes are strict and reads tolerant, as settings are, but by the row: one
 * that cannot be read is left out by itself. It stays in the table, where a
 * newer build that wrote it can still read it.
 */
export interface KeptArrangement {
  owner: string
  host: string
  layout: SavedArrangement
  /** When it was last changed or shown, in milliseconds, as a read says it. */
  usedAt?: number | undefined
}

/** Set once today's tabs were brought over. No setting: every reader of settings passes over it. */
const BROUGHT_OVER_KEY = 'tabsBroughtOver'

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value)

/** Why `pane` is not a panel that is written down, by the check every one in `paneLayout` gets. */
const paneProblem = (pane: unknown): string | null =>
  validateSetting('paneLayout', { root: { panes: [pane], activeId: null }, focused: 0 })

const isName = (value: unknown): boolean => value === null || typeof value === 'string'
const isShare = (value: unknown): boolean => typeof value === 'number' && value >= 0 && value <= 1
const EDGES: readonly unknown[] = ['left', 'right', 'top', 'bottom']

/** Whether `value` is a place on the screens that a window can have. */
const isWindow = (value: unknown): boolean =>
  isRecord(value) &&
  [value.x, value.y, value.width, value.height].every(Number.isFinite) &&
  (value.width as number) > 0 &&
  (value.height as number) > 0 &&
  ['normal', 'maximized', 'fullscreen'].includes(value.state as string)

/** Why `trail` is not what a panel can go back and forward to, or null when it is. */
function trailProblem(trail: unknown): string | null {
  if (!isRecord(trail) || !Array.isArray(trail.behind) || !Array.isArray(trail.ahead)) return "expected a panel's trail"
  const entries = [...(trail.behind as unknown[]), ...(trail.ahead as unknown[])]
  if (entries.length > TRAIL_MAX) return `expected at most ${String(TRAIL_MAX)} things in a trail`
  for (const entry of entries) {
    if (isRecord(entry) && entry.kind === 'page') {
      if (typeof entry.address !== 'string' || entry.address === '' || entry.address.length > TRAIL_ADDRESS_MAX) return "expected a web page's address"
      continue
    }
    const problem = paneProblem(entry)
    if (problem !== null) return problem
  }
  return null
}

/** Whether `home` is a tree of panels' names (`HomeTree`). */
const isHome = (home: unknown): boolean =>
  typeof home === 'string' ||
  (isRecord(home) &&
    (home.axis === 'row' || home.axis === 'column') &&
    Array.isArray(home.children) &&
    Array.isArray(home.sizes) &&
    home.children.length > 1 &&
    home.children.length === home.sizes.length &&
    home.sizes.every((size) => Number.isFinite(size) && (size as number) > 0) &&
    home.children.every(isHome))

const areHomes = (homes: unknown): boolean => homes === undefined || (isRecord(homes) && Object.values(homes).every(isHome))

/** Whether a place has more than its one panel, whose tabs are written down apart (`SavedArrangement.tabs`). */
const hasCrowdedGroup = (node: SavedPaneNode): boolean =>
  isSavedSplit(node) ? node.children.some(hasCrowdedGroup) : node.panes.length > 1

/** Why `value` is not an arrangement of this build's form, or null when it is. */
function arrangementProblem(value: unknown): string | null {
  if (!isRecord(value)) return 'expected an arrangement'
  if (value.format !== ARRANGEMENT_FORMAT) return `expected form ${String(ARRANGEMENT_FORMAT)}`
  const { tiled, floating, floatFocused, aside = [], homes, tabs = {}, zoomed, marks } = value
  if (tiled === null) return 'expected the tiled panels'
  const problem = validateSetting('paneLayout', tiled)
  if (problem !== null) return problem
  if (hasCrowdedGroup((tiled as SavedPaneLayout).root)) return 'expected one panel to a group'
  if (!isName(floatFocused) || !isName(zoomed)) return 'expected a panel or null'
  if (!Array.isArray(floating)) return 'expected the floating panels'
  for (const panel of floating as unknown[]) {
    if (!isRecord(panel)) return 'expected a floating panel'
    const { pane, at, home, window = null } = panel
    const floats = paneProblem(pane)
    if (floats !== null) return floats
    if (!isRecord(at) || ![at.x, at.y, at.width, at.height].every(isShare) || at.width === 0 || at.height === 0) {
      return 'expected where a panel floats'
    }
    if (home !== null && !(isRecord(home) && typeof home.beside === 'string' && EDGES.includes(home.edge))) {
      return 'expected where a floating panel goes back to'
    }
    if (window !== null && !isWindow(window)) return "expected where a panel's window is"
  }
  if (!Array.isArray(aside)) return 'expected the panels set aside'
  for (const pane of aside as unknown[]) {
    const isAside = paneProblem(pane)
    if (isAside !== null) return isAside
  }
  if (!areHomes(homes)) return 'expected where the panels set aside go back to'
  if (!isRecord(tabs)) return 'expected the tabs behind each panel'
  for (const behind of Object.values(tabs)) {
    if (!isRecord(behind) || !Array.isArray(behind.before) || !Array.isArray(behind.after)) return "expected a panel's tabs"
    const all = [...(behind.before as unknown[]), ...(behind.after as unknown[])]
    if (all.length >= TABS_MAX) return `expected at most ${String(TABS_MAX)} tabs in a panel`
    for (const pane of all) {
      const isTab = paneProblem(pane)
      if (isTab !== null) return isTab
    }
  }
  if (!isRecord(marks)) return "expected the panels' marks"
  for (const mark of Object.values(marks)) {
    if (!isRecord(mark)) return "expected a panel's marks"
    if ([mark.spot, mark.strip, mark.placed, mark.listed].some((set) => set !== undefined && set !== true)) return 'expected a mark or none'
    const trail = mark.trail === undefined ? null : trailProblem(mark.trail)
    if (trail !== null) return trail
    if (mark.maker === undefined) continue
    if (!isRecord(mark.maker) || mark.maker.kind !== 'session') return "expected a panel's session"
    const made = paneProblem(mark.maker)
    if (made !== null) return made
  }
  return null
}

function readLayout(text: string): SavedArrangement | null {
  try {
    const value: unknown = JSON.parse(text)
    // Without the places what is minimized goes back to, it still opens.
    if (isRecord(value) && !areHomes(value.homes)) delete value.homes
    return arrangementProblem(value) === null ? (value as SavedArrangement) : null
  } catch {
    return null
  }
}

/** How many conversations keep an arrangement: those used last. */
export const KEPT_CONVERSATIONS = 500

/** Removes the arrangements of every conversation but the `KEPT_CONVERSATIONS` used last. A group's stays until the group goes. */
export function pruneArrangements(store: Store, keep: number = KEPT_CONVERSATIONS): void {
  store.raw
    .prepare(
      `DELETE FROM arrangements WHERE rowid IN (
         SELECT rowid FROM arrangements WHERE owner NOT IN (@before, @loose) AND substr(owner, 1, length(@group)) <> @group
         ORDER BY updated_at DESC LIMIT -1 OFFSET @keep)`
    )
    .run({ before: OPEN_BEFORE_OWNER, loose: LOOSE_OWNER, group: GROUP_OWNER_PREFIX, keep })
}

const owned = (host: string, owner: string) => and(eq(arrangements.host, host), eq(arrangements.owner, owner))

/** Every arrangement that can be read, the one changed last first. */
export function readArrangements(store: Store): KeptArrangement[] {
  return store.db
    .select()
    .from(arrangements)
    .all()
    .sort((a, b) => (a.updatedAt < b.updatedAt ? 1 : a.updatedAt > b.updatedAt ? -1 : 0))
    .flatMap(({ owner, host, layout: text, updatedAt }) => {
      const layout = readLayout(text)
      return layout === null ? [] : [{ owner, host, layout, usedAt: Date.parse(updatedAt) }]
    })
}

/** One owner's arrangement, or null when it has none that can be read. */
export function readArrangement(store: Store, host: string, owner: string): SavedArrangement | null {
  const row = store.db.select().from(arrangements).where(owned(host, owner)).get()
  return row === undefined ? null : readLayout(row.layout)
}

/**
 * Keeps an owner's arrangement in place of the one it had. One that could not
 * be read back is refused. It counts as changed after every other, also where
 * two are written in one millisecond: the last one is read first.
 */
export function writeArrangement(store: Store, { owner, host, layout }: KeptArrangement, now: () => number = Date.now): void {
  const problem = owner === '' || host === '' ? 'expected an owner and its host' : arrangementProblem(layout)
  if (problem !== null) throw new SettingsValidationError([`arrangement: ${problem}`])
  const newest = store.db.select({ at: max(arrangements.updatedAt) }).from(arrangements).get()?.at
  const after = newest == null ? 0 : Date.parse(newest) + 1 || 0
  const row = { layout: JSON.stringify(layout), updatedAt: new Date(Math.max(now(), after)).toISOString() }
  store.db
    .insert(arrangements)
    .values({ owner, host, ...row })
    .onConflictDoUpdate({ target: [arrangements.host, arrangements.owner], set: row })
    .run()
}

export function removeArrangement(store: Store, host: string, owner: string): void {
  store.db.delete(arrangements).where(owned(host, owner)).run()
}

/** What `from` owned, owned by `to`, as `renameOwner` has it. False when `from` owned nothing. */
export function renameArrangementOwner(store: Store, host: string, from: string, to: string): boolean {
  if (to === '') throw new SettingsValidationError(['arrangement: expected an owner'])
  return store.db.transaction((tx) => {
    if (tx.select({ owner: arrangements.owner }).from(arrangements).where(owned(host, from)).get() === undefined) return false
    if (from === to) return true
    tx.delete(arrangements).where(owned(host, to)).run()
    tx.update(arrangements).set({ owner: to }).where(owned(host, from)).run()
    return true
  })
}

/** Whether the tabs of an earlier build were brought over already. */
export const tabsWereBroughtOver = (store: Store): boolean =>
  store.db.select().from(appSettings).where(eq(appSettings.key, BROUGHT_OVER_KEY)).get() !== undefined

/**
 * Keeps what an earlier build's tabs became (`arrangementsFromTabs`), once: all
 * of them or none, and nothing the second time. An arrangement its owner has
 * already is not replaced. `paneLayout` is left as it was last written, which
 * is what an older build started after this one opens.
 */
export function bringTabsOver(store: Store, brought: readonly KeptArrangement[], now: () => number = Date.now): boolean {
  return store.raw.transaction(() => {
    if (tabsWereBroughtOver(store)) return false
    for (const kept of brought) {
      const row = store.db.select().from(arrangements).where(owned(kept.host, kept.owner)).get()
      if (row === undefined) writeArrangement(store, kept, now)
    }
    store.db.insert(appSettings).values({ key: BROUGHT_OVER_KEY, value: 'true' }).run()
    return true
  })()
}
