import { useEffect, useState } from 'react'
import {
  frontPluginPage,
  goBack,
  goForward,
  hasTrail,
  nextOnTrail,
  paneId,
  pluginPageId,
  refreshPanels,
  TRAIL_ADDRESS_MAX,
  type Arrangement,
  type PanelRef,
  type TrailWay
} from '@floti/core/types'
import type { PanelTrail } from '@floti/ui'
import type { BrowserState } from '../../../../shared/ipc'
import { pluginTabKey } from '../pluginFrames'
import type { BrowserPanesState } from '../useBrowsers'
import type { PanelScroll } from './panelScroll'
import type { DrawnAt } from './panelViews'

export interface TrailsDeps {
  browsers: Pick<BrowserPanesState, 'views' | 'open' | 'back' | 'forward' | 'availability'>
  scroll: PanelScroll
  /** Something comes back in a panel. */
  onBack: (ref: PanelRef) => void
  /** Gives the keyboard to the panel in focus, once what changed is drawn. */
  keyboardToPanel: () => void
}

export type TrailAt = Pick<DrawnAt, 'arrangement' | 'commit' | 'isOut'>

export interface Trails {
  /** What a panel's Back and Forward do, each absent where there is nowhere to go. Undefined for a panel that has none. */
  of: (ref: PanelRef, at: TrailAt) => PanelTrail | undefined
}

/** Runs what it is given, and nothing while that is still running. */
function oneAtATime(): (run: () => Promise<void>) => void {
  let isRunning = false
  return (run) => {
    if (isRunning) return
    isRunning = true
    void run().finally(() => {
      isRunning = false
    })
  }
}

/** What it is scrolled by, once it is drawn again (`PanelScroll`). */
function scrollKeys(ref: PanelRef): string[] {
  const page = ref.kind === 'plugin-pages' ? frontPluginPage(ref) : null
  if (ref.kind === 'plugin-pages') return page === null ? [] : [pluginPageId(ref.plugin, page)]
  return ref.kind === 'plugin' ? [pluginTabKey(ref)] : [paneId(ref)]
}

/**
 * Back and forward in a panel. A web page's own addresses come first, and past
 * them what the panel held before it, as the arrangement keeps it (`Trail`).
 */
export function useTrails({ browsers, scroll, onBack, keyboardToPanel }: TrailsDeps): Trails {
  /** A web page being opened again: a second press meanwhile would open another. */
  const [openAgain] = useState(oneAtATime)

  const wayOf = (ref: PanelRef, { arrangement, commit, isOut }: TrailAt, way: TrailWay): (() => void) | undefined => {
    const id = paneId(ref)
    const page = ref.kind === 'browser' && ref.page !== undefined ? browsers.views.get(ref.page) : undefined
    if (page !== undefined && (way === 'back' ? page.canGoBack : page.canGoForward)) return () => browsers[way](page.id)
    const next = nextOnTrail(arrangement, id, way)
    if (next === null) return undefined
    const step = way === 'back' ? goBack : goForward
    const go = (as?: PanelRef): void => {
      scroll.await(scrollKeys(next))
      onBack(next)
      commit((current) => step(current, id, as))
      if (!isOut) keyboardToPanel()
    }
    if (next.kind !== 'browser' || (next.page !== undefined && browsers.views.has(next.page))) return () => go()
    return () => {
      if (!browsers.availability.available) {
        go({ kind: 'browser' })
        return
      }
      openAgain(async () => {
        const state = await browsers.open({ project: null, ...(next.address === undefined ? {} : { url: next.address }), ...(next.page === undefined ? {} : { was: next.page }) })
        if (state !== null) go({ ...next, page: state.id })
      })
    }
  }

  return {
    of: (ref, at) => (hasTrail(ref) ? { onBack: wayOf(ref, at, 'back'), onForward: wayOf(ref, at, 'forward') } : undefined)
  }
}

/** A web page's address as it is kept to open it again: without who signs in, and none for what is no page on the web. */
export function lastingAddress(address: string): string | undefined {
  if (!URL.canParse(address)) return undefined
  const url = new URL(address)
  if (url.protocol !== 'http:' && url.protocol !== 'https:') return undefined
  url.username = ''
  url.password = ''
  return url.href.length > TRAIL_ADDRESS_MAX ? undefined : url.href
}

/** Keeps the address of every web page held in its panel's ref, which is what a trail opens it by once it is closed. */
export function useLearnAddresses(
  held: readonly PanelRef[],
  views: ReadonlyMap<number, BrowserState>,
  commitHeld: (op: (arrangement: Arrangement) => Arrangement) => void
): void {
  useEffect(() => {
    const learned = (ref: PanelRef): PanelRef => {
      const page = ref.kind === 'browser' && ref.page !== undefined ? views.get(ref.page) : undefined
      if (ref.kind !== 'browser' || page === undefined) return ref
      const address = lastingAddress(page.url)
      if (address === ref.address) return ref
      return { kind: 'browser', page: page.id, ...(address === undefined ? {} : { address }) }
    }
    if (held.some((ref) => learned(ref) !== ref)) commitHeld((current) => refreshPanels(current, learned))
  }, [held, views, commitHeld])
}
