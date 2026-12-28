import {
  frontOf,
  hostOf,
  isAside,
  isFloating,
  marksOf,
  paneId,
  panelsOf,
  placeRects,
  standsBeside,
  trailLengths,
  tiledPlace,
  type Arrangement,
  type PaneEdge,
  type PanelRef
} from '@floti/core/types'
import { groupFor, placeOf, type HeldArrangement } from '../arrangements'
import type { DesktopToolResult } from '../host/desktopTools'
import { panelName, type Here } from './plan'

/**
 * What `desktop_panels` answers, and `desktop_arrange` of what it changed:
 * which panels there are and where each stands. It holds nothing of what is in
 * them: no conversation, no output, no text of a file or a page. The types
 * have no field for that.
 */

/** What the window knows of what a panel shows. */
export interface PanelNames {
  /** What a panel is called: never what a program in a terminal calls itself, which may be a conversation's title. */
  titleOf: (ref: PanelRef) => string
  /** What an agent is told a session is called: never a name that may be made from its first prompt. */
  sessionTitle: (host: string, session: number) => string
  /** The address of a web page. */
  addressOf: (page: number) => string | undefined
  hostName: (host: string) => string
}

export interface PanelSaid {
  id: string
  kind: string
  title: string
  path?: string
  address?: string
  session?: number
  artifact?: string
  /** The panel it is beside, and on which side of it. */
  beside?: string
  side?: PaneEdge
  /** The tab in front of it, in the panel both are in. */
  behind?: string
  /** Its share of the room. */
  width?: number
  height?: number
  kept: boolean
  /** How many things it can go back and forward to. Which they are is not said. */
  back?: number
  forward?: number
  focused?: true
  zoomed?: true
  /** In a window of its own. */
  window?: true
  /** In the strip along the bottom. */
  minimized?: true
}

/** Whose an arrangement is: a session's, a group's, or neither. Of one on another computer, which that is. */
interface Whose {
  session?: number
  group?: string
  computer?: string
}

export interface GroupSaid {
  id: string
  name: string
  sessions: number[]
}

export interface Said {
  onShow: (Whose & { page?: string }) | null
  groups: GroupSaid[]
  arrangements: Array<Whose & { panels: PanelSaid[] }>
}

/** An address without what may be secret in it: who signs in, what is asked and where on the page. */
function plainAddress(address: string): string {
  try {
    const url = new URL(address)
    return url.protocol === 'http:' || url.protocol === 'https:' ? `${url.origin}${url.pathname}` : url.protocol
  } catch {
    return ''
  }
}

/**
 * What a web page is called. One that says no title is called by its address,
 * in Chromium's spelling or ours, and a title may hold one: each goes as plain
 * as the address does.
 */
export function plainTitle(title: string, address: string | undefined): string {
  if (/^(https?|data|blob|file|about|javascript):/i.test(title)) return plainAddress(title)
  const host = address !== undefined && URL.canParse(address) ? new URL(address).host : ''
  const bare = title.replace(/^[^/@\s]*@/, '')
  if (host !== '' && bare.toLowerCase().startsWith(host) && /^([/?#]|$)/.test(bare.slice(host.length))) return plainAddress(address!)
  return title.replace(/(\S*[./:]\S*?)[?#]\S+/g, '$1')
}

const rounded = (share: number): number => Math.round(share * 100) / 100

function panelSaid(arrangement: Arrangement, ref: PanelRef, here: Here, names: PanelNames): PanelSaid {
  const id = paneId(ref)
  const place = tiledPlace(arrangement.tiled, id)
  const rect = place === undefined ? undefined : placeRects(arrangement.tiled.root).get(place.id)
  const stands = place === undefined ? null : standsBeside(arrangement, id)
  const beside = stands === null ? undefined : panelsOf(arrangement).find((each) => paneId(each) === stands.beside)
  const front = panelsOf(arrangement).find((each) => paneId(each) === frontOf(arrangement, id))
  const address = ref.kind === 'browser' && ref.page !== undefined ? names.addressOf(ref.page) : undefined
  const title = ref.kind === 'session' ? names.sessionTitle(hostOf(ref), ref.id) : names.titleOf(ref)
  const { back, forward } = trailLengths(arrangement, id)
  return {
    id: panelName(ref, here),
    kind: ref.kind === 'browser' ? 'web page' : ref.kind,
    title: ref.kind === 'browser' ? plainTitle(title, address) : title,
    ...(ref.kind === 'file' || ref.kind === 'project' || ref.kind === 'terminal' ? { path: ref.path } : {}),
    ...(ref.kind === 'files' ? { path: ref.root } : {}),
    ...(address === undefined ? {} : { address: plainAddress(address) }),
    ...(ref.kind === 'session' ? { session: ref.id } : {}),
    ...(ref.kind === 'artifact' ? { artifact: ref.artifact } : {}),
    ...(stands === null || beside === undefined ? {} : { beside: panelName(beside, here), side: stands.edge }),
    ...(rect === undefined ? {} : { width: rounded(rect.width), height: rounded(rect.height) }),
    ...(front !== undefined && front !== ref && { behind: panelName(front, here) }),
    kept: !marksOf(arrangement, id).spot,
    ...(back > 0 && { back }),
    ...(forward > 0 && { forward }),
    ...(place !== undefined && place.id === arrangement.tiled.focused && { focused: true as const }),
    ...(arrangement.zoomed === id && { zoomed: true as const }),
    ...(isFloating(arrangement, id) && { window: true as const }),
    ...(isAside(arrangement, id) && { minimized: true as const })
  }
}

const whose = ({ session, group }: Pick<HeldArrangement, 'session' | 'group'>): Whose =>
  group !== undefined ? { group } : session === null ? {} : { session: session.id }

const sessionsIn = (arrangement: Arrangement, host: string): number[] =>
  panelsOf(arrangement).flatMap((ref) => (ref.kind === 'session' && hostOf(ref) === host ? [ref.id] : []))

const arrangementSaid = (held: HeldArrangement, here: Here, names: PanelNames): Said['arrangements'][number] => ({
  ...whose(held),
  panels: panelsOf(held.arrangement).map((ref) => panelSaid(held.arrangement, ref, here, names))
})

/** What is on show and the groups, with the panels of `about`. Of another computer it says which, and no more. */
export function saidOf(here: Here, about: readonly HeldArrangement[], names: PanelNames): Said {
  const { window, host } = here
  const front = window.shown === null ? undefined : window.all.get(window.shown)
  const page = window.page === null ? {} : { page: window.page.kind }
  return {
    onShow:
      front === undefined
        ? window.page === null
          ? null
          : page
        : { ...(front.host === host ? whose(front) : { computer: names.hostName(front.host) }), ...page },
    groups: (here.groups ?? []).map(({ id, name, arrangement }) => ({ id, name, sessions: sessionsIn(arrangement, host) })),
    arrangements: about.map((held) => arrangementSaid(held, here, names))
  }
}

/** The arrangement a `desktop_panels` call asks for, or the sentence saying why there is none. Null for nothing on show. */
export function askedFor(asked: { session?: number; group?: string }, here: Here): HeldArrangement | string | null {
  const { window, host } = here
  if (asked.group !== undefined) {
    const group = here.groups?.find(({ id }) => id === asked.group)
    return group === undefined
      ? `There is no group ${asked.group}.`
      : { session: null, group: group.id, host, arrangement: group.arrangement }
  }
  if (asked.session !== undefined) {
    const line = here.session(asked.session)?.line
    const [own] = line ?? []
    if (line === undefined || own === undefined) return `There is no session ${String(asked.session)} on this computer in Floti.`
    const inGroup = groupFor(window, own, here.known)
    if (inGroup !== null) return askedFor({ group: inGroup.group }, here)
    const held = window.all.get(paneId(own))
    if (held !== undefined) return held
    const left = here.kin.leftOf(own)
    if (left !== undefined) return { session: own, host, arrangement: left }
    return window.all.get(placeOf(window, line)?.key ?? '') ?? `Session ${String(asked.session)} was not opened yet, so it has no panels.`
  }
  const front = window.shown === null ? undefined : window.all.get(window.shown)
  return front?.host === host ? front : null
}

const quoted = (text: string): string => `“${text}”`

function whoseWords(one: Whose, groups: readonly GroupSaid[]): string {
  if (one.computer !== undefined) return `something on ${one.computer}`
  if (one.session !== undefined) return `session ${String(one.session)}`
  if (one.group !== undefined) return `the group ${quoted(groups.find(({ id }) => id === one.group)?.name ?? one.group)}`
  return 'panels of no session'
}

function panelWords(panel: PanelSaid): string {
  const shows = panel.path ?? panel.address
  return [
    `- ${panel.id} ${quoted(panel.title)}`,
    ...(shows === undefined || panel.id.includes(shows) ? [] : [shows]),
    ...(panel.beside === undefined ? [] : [`${panel.side!} of ${panel.beside}`]),
    ...(panel.behind === undefined ? [] : [`a tab behind ${panel.behind}`]),
    ...(panel.width === undefined ? [] : [`${String(panel.width)} wide, ${String(panel.height)} high`]),
    ...(panel.kept ? [] : ['not kept']),
    ...(panel.back === undefined ? [] : [`${String(panel.back)} back`]),
    ...(panel.forward === undefined ? [] : [`${String(panel.forward)} forward`]),
    ...(panel.focused ? ['in focus'] : []),
    ...(panel.zoomed ? ['zoomed'] : []),
    ...(panel.window ? ['in its own window'] : []),
    ...(panel.minimized ? ['minimized'] : [])
  ].join(', ')
}

/** The answer an agent reads, with the same as JSON for `--json`. */
export function answerOf(said: Said, before: readonly string[] = []): DesktopToolResult {
  const { onShow, groups, arrangements } = said
  const page = onShow?.page === undefined ? '' : `, under the page ${onShow.page}`
  const lines = [
    ...before,
    onShow === null ? 'Nothing is on show.' : `On show: ${whoseWords(onShow, groups)}${page}.`,
    ...(groups.length === 0 ? [] : ['Groups:']),
    ...groups.map(({ id, name, sessions }) => `- ${id} ${quoted(name)}: ${sessions.length === 0 ? 'no session that is open' : `sessions ${sessions.join(', ')}`}`),
    ...arrangements.flatMap(({ panels, ...one }) => [`Panels of ${whoseWords(one, groups)}:`, ...(panels.length === 0 ? ['none'] : panels.map(panelWords))])
  ]
  return {
    content: [
      { type: 'text', text: lines.join('\n') },
      { type: 'text', text: JSON.stringify(said) }
    ]
  }
}

export const refused = (sentence: string): DesktopToolResult => ({ content: [{ type: 'text', text: sentence }], isError: true })
