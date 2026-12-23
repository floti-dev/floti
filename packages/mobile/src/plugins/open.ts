import type { PageAddress } from './address'
import type { Params } from './calls'

/** The pages on the screen, for the sheets over them. */
export interface PageOnScreen {
  /** Has the page do one of its header's actions. */
  action(id: string): void
  reload(): void
}

const pages = new Map<number, PageOnScreen>()
let last = 0

/** Names `page` for a sheet's route. */
export function namePage(page: PageOnScreen): { id: number; close: () => void } {
  const id = ++last
  pages.set(id, page)
  return { id, close: () => void pages.delete(id) }
}

export const pageNamed = (id: number): PageOnScreen | undefined => pages.get(id)

/** One page, by what it was opened with: opened so again, it is the same one. */
export function pageKey({ hostId, plugin, surface, name, params = {} }: PageAddress & { params?: Params }): string {
  const given = Object.entries(params).sort(([a], [b]) => (a < b ? -1 : 1))
  return JSON.stringify([hostId, plugin, surface, name, given])
}
