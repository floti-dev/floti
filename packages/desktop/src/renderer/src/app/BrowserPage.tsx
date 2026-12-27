import { useCallback, useMemo, type JSX } from 'react'
import { BrowserPane, browserPageBlank, type ConsoleEntry, type PageHole } from '@floti/ui'
import type { BrowserState } from '../../../shared/ipc'
import { usePanelWindow } from './panels/panelBody'
import { panelWindowName } from './panels/panelWindowNames'
import type { BrowserPanesState } from './useBrowsers'

const NO_ENTRIES: ConsoleEntry[] = []

export interface BrowserPageProps {
  page: BrowserState
  browsers: BrowserPanesState
  /** Where the caret should go in this page's bar, or null. */
  focusRequest: 'address' | 'find' | null
  onFocusRequestDone: () => void
  searchEngine: string | null
  canShare: boolean
  consoleOpen: boolean
  onToggleConsole: (page: number) => void
  onOpenExternal: (url: string) => void
}

/**
 * One web page with its own bar, wherever the window puts it; any number can
 * be on screen. Drawn with the page's id as its key, so another page in the
 * same place gets a bar of its own rather than the last one's address.
 */
export function BrowserPage({ page, browsers, onToggleConsole, ...rest }: BrowserPageProps): JSX.Element {
  const { id } = page
  const { sendBounds, menuLayerIn } = browsers
  const view = usePanelWindow()
  const name = panelWindowName(view)
  const layer = useMemo(() => menuLayerIn(name), [menuLayerIn, name])
  const blank = browserPageBlank(page)
  const onBounds = useCallback((hole: PageHole) => sendBounds(id, hole, !blank, name), [sendBounds, id, blank, name])
  return (
    <BrowserPane
      {...rest}
      state={page}
      entries={browsers.entries.get(id) ?? NO_ENTRIES}
      still={browsers.stills.get(id) ?? null}
      // The bar's menus and suggestions hang over the page, drawn in the menu
      // layer above it: nothing stands down for them.
      layer={layer}
      view={view}
      onBounds={onBounds}
      onSuggest={browsers.suggest}
      onForget={browsers.forget}
      onClearHistory={browsers.clearHistory}
      onShareTargets={browsers.shareTargets}
      onShare={(session) => browsers.share(id, session)}
      onNavigate={(input) => browsers.navigate(id, input)}
      onBack={() => browsers.back(id)}
      onForward={() => browsers.forward(id)}
      onReload={(hard) => browsers.reload(id, hard)}
      onStop={() => browsers.stop(id)}
      onDevTools={() => browsers.devtools(id)}
      onFind={(query, forward) => browsers.find(id, query, forward)}
      onStopFind={() => browsers.stopFind(id)}
      onZoom={(level) => browsers.zoom(id, level)}
      onClearStorage={() => browsers.clearStorage(id)}
      onEvaluate={(source) => browsers.evaluate(id, source)}
      onToggleConsole={() => onToggleConsole(id)}
    />
  )
}
