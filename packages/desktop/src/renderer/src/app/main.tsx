import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import '@floti/ui/styles.css'
import { App } from './App'
import { desktop, localHostStep } from './bridge'
import { installOverlayInspector, installRoutedBridge, installTerminalInspector } from './inspect'
import { SetupWindow } from './setup/SetupWindow'
import { TextMenu } from './TextMenu'
import { watchForRepaint } from './terminalRepaint'
import { applyShape } from './theme'
import { paintTheme } from './themePaint'

const container = document.getElementById('root')
if (!container) throw new Error('#root is missing from index.html')

/**
 * Which window this page is: the guided first run's setup window, which main
 * opens on this page with `?window=setup`, or the shell. One page and one
 * bundle, so both run with the same preload, guards and IPC boundary.
 */
const setupWindow = new URLSearchParams(window.location.search).get('window') === 'setup'

// See inspect.ts: the terminals live outside React, and so does the flag that
// says a modal is up. This is how a check driving the real window sees either.
installTerminalInspector()
installOverlayInspector()
installRoutedBridge(desktop)
// The terminals live outside React too, and so does what spoils their glyphs.
watchForRepaint(desktop)

/*
 * The theme and the shape are painted before React's first frame, not after:
 * the palette is data the main process holds, so until it arrives the document
 * has no colours at all, and a first render without it would be a frame of
 * black text on the window's background. One round trip, before anything is on
 * screen to flash. If either read fails the app still mounts - `useLauncher`
 * reads both again and the stylesheet's shape defaults stand in until then.
 */
void Promise.allSettled([desktop.invoke('theme:current'), desktop.invoke('settings:read')])
  .then(([theme, settings]) => {
    if (theme.status === 'fulfilled') paintTheme(theme.value)
    if (settings.status === 'fulfilled') applyShape(settings.value)
  })
  .finally(() => {
    createRoot(container).render(
      <StrictMode>
        {setupWindow ? <SetupWindow bridge={desktop} hostStep={localHostStep} /> : <App />}
        <TextMenu />
      </StrictMode>
    )
  })
