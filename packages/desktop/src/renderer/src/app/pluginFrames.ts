import { useSyncExternalStore } from 'react'
import { paneId, type PaneRef } from '@floti/core/types'
import { parkFrame, placeFrame } from '@floti/ui'
import { createPluginRelay, type FrameState, type PluginRelay, type RelayHooks, type SurfaceSpec } from '../plugins/relay'
import { hostFrameKey } from '../../../shared/plugins/origin'
import { bridgeFor, desktop } from './bridge'
import { eachWindow } from './panels/flotiWindows'

/**
 * The window's plugin frames: one iframe per open page of a plugin's, owned outside
 * React.
 *
 * The desktop moves panels all the time - going to another session unmounts
 * the ones on show, a panel dragged elsewhere renders under another parent,
 * putting the sidebar away unmounts what is in it - and each of those would restart the plugin
 * with its state gone.
 *
 * So the frame lives here and a component only says where it should be, the
 * shape `terminals.ts` has for the same reason. A frame is moved without
 * reloading, and one with no slot on screen is parked rather than removed
 * (`placeFrame` and `parkFrame` in `@floti/ui`). It ends when its
 * surface is closed, its plugin is switched off or removed, or the page moves
 * to a new revision - never because a render happened to unmount it.
 *
 * Everything said to or heard from the pages is the relay's (`relay.ts`). A
 * remote host's page (`SurfaceSpec.host`) is on that host's own origin for the
 * plugin, its calls go over that host's bridge (`bridgeFor`), and its frame's
 * key names the host (`hostFrameKey`), so This PC's copy of the same plugin
 * never shares its frame, storage or calls.
 */

/**
 * The frame key of a plugin's page in a panel of its own: its panel's id on its host, with the host named
 * the way every plugin frame names one (`hostFrameKey`).
 */
export function pluginTabKey(ref: Extract<PaneRef, { kind: 'plugin' }>): string {
  const { host, ...here } = ref
  return hostFrameKey(host, paneId(here))
}

let relay: PluginRelay | null = null

function frames(): PluginRelay {
  // A remote host's page calls and hears that host alone, over its bridge.
  relay ??= createPluginRelay({ win: window, eachWindow, ipc: desktop, hostIpc: bridgeFor })
  return relay
}

/** Shows the surface's frame in `slot`, making it the first time. */
export function attachPluginFrame(spec: SurfaceSpec, slot: HTMLElement): void {
  const relayed = frames()
  placeFrame(slot, relayed.open(spec))
  relayed.setVisible(spec.key, true)
}

/** The slot is going away: park the frame, unless it has already moved on to another slot. */
export function detachPluginFrame(key: string, slot: HTMLElement): void {
  const element = slot.querySelector<HTMLIFrameElement>(`:scope > iframe[data-plugin-frame="${CSS.escape(key)}"]`)
  if (element === null) return
  frames().setVisible(key, false)
  parkFrame(slot, element)
}

/** The surface was closed: the page ends here. */
export function disposePluginFrame(key: string): void {
  relay?.dispose(key)
}

/** Every frame of a plugin that was switched off or removed, or of surfaces it no longer declares. */
export function disposePluginFrames(predicate: (spec: SurfaceSpec) => boolean): void {
  relay?.disposeWhere(predicate)
}

export function reloadPluginFrame(key: string): void {
  relay?.reload(key)
}

export function pluginFrameSpecs(): SurfaceSpec[] {
  return relay?.specs() ?? []
}

/** An event for one surface - a panel's header action, a command - held until its page is connected. */
export function emitToPluginFrame(key: string, name: 'command' | 'action', data: unknown): void {
  frames().emit(key, name, data)
}

/**
 * The same, for a surface that may not be on screen yet: its frame is made
 * now, holding the event, and loads when its slot renders and takes it.
 */
export function queueToPluginFrame(spec: SurfaceSpec, name: 'command' | 'action', data: unknown): void {
  const relayed = frames()
  relayed.open(spec)
  relayed.emit(spec.key, name, data)
}

/** What the window does with a page's keys and titles. Set by the app once; it outlives renders. */
export function setPluginFrameHooks(hooks: RelayHooks): void {
  frames().setHooks(hooks)
}

/** A surface's frame state, for drawing its error over it. Null when there is no frame yet. */
export function usePluginFrameState(key: string): FrameState | null {
  return useSyncExternalStore(
    (listener) => frames().subscribe(listener),
    () => frames().state(key)
  )
}

/** For a test's teardown: every frame and listener gone, the next use starts fresh. */
export function resetPluginFrames(): void {
  relay?.destroy()
  relay = null
}
