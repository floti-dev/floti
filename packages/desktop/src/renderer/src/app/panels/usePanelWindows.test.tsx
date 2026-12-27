import { act, render, type RenderResult } from '@testing-library/react'
import type { JSX } from 'react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { FloatingWindow, PanelRef } from '@floti/core/types'
import type { OwnWindow } from '@floti/ui'
import type { OutPanel } from '../arrangements'
import { bridge } from '../bridge.testkit'
import type { PanelView } from './PanelArea'
import { PanelApart } from './PanelApart'
import { PanelBody } from './panelBody'
import { usePanelWindows, useWindowsFollow } from './usePanelWindows'
import { useStandIns } from './useStandIns'

vi.mock('../bridge', () => import('../bridge.testkit'))

const AT: FloatingWindow = { x: 10, y: 20, width: 800, height: 600, state: 'normal' }
/** A panel that is out, and whether Floti can say what it shows. */
interface Shown {
  id: string
  isKnown: boolean
}

let child: OwnWindow
let floti: RenderResult

beforeEach(() => {
  bridge.reset()
  bridge.answer('panelWindow:open', () => 'floti-panel-1')
  vi.spyOn(window, 'open').mockImplementation(() => {
    child = document.body.appendChild(document.createElement('iframe')).contentWindow as OwnWindow
    return child
  })
})
afterEach(() => {
  floti.rerender(<Follows panel={null} />)
  vi.restoreAllMocks()
  document.body.replaceChildren()
})

/** The panel's window as Floti's draws it. */
function Follows({ panel }: { panel: Shown | null }): JSX.Element {
  const windows = usePanelWindows()
  const out: OutPanel[] = panel === null ? [] : [{ id: panel.id, key: 'k', ref: { kind: 'settings' } as PanelRef, window: AT }]
  const known = new Map<string, PanelView>(
    panel?.isKnown === true
      ? [[panel.id, { subject: { name: `Panel ${panel.id}`, icon: { kind: 'file' }, owner: null, facts: [] }, body: `Shows ${panel.id}` }]]
      : []
  )
  const views = useStandIns(known, out, () => 'It is away')
  const drawn = [...views].filter(([id]) => windows.open.has(id))
  useWindowsFollow(
    windows,
    out.map(({ id, window }) => ({ id, window, title: views.get(id)?.subject.name ?? null })),
    drawn.map(([id]) => id),
    { onReturn: vi.fn(), onMoved: vi.fn() }
  )
  return (
    <>
      {drawn.map(([id, view]) => (
        <PanelBody key={id} id={id} bodies={windows.bodies}>
          {view.body}
        </PanelBody>
      ))}
      {drawn.map(([id, view]) => (
        <PanelApart key={id} at={windows.open.get(id)!} view={view} panelKey="Ctrl+Space" layer={null} onReturn={vi.fn()} />
      ))}
    </>
  )
}
const show = (panel: Shown): Promise<void> => act(async () => floti.rerender(<Follows panel={panel} />))
const start = async (): Promise<void> => {
  await act(async () => {
    floti = render(<Follows panel={{ id: 'a', isKnown: true }} />)
  })
  await vi.waitFor(() => expect(shows()).toContain('Shows a'))
}
const shows = (): string => child.document.body.textContent

it('draws the session that goes on from an ended one in the window of that one', async () => {
  await start()
  await show({ id: 'b', isKnown: true })
  expect(shows()).toContain('Panel b')
  expect(shows()).toContain('Shows b')
  expect(shows()).not.toContain('Shows a')
  expect(bridge.invoked('panelWindow:open')).toHaveLength(1)
})

it('keeps the header while Floti cannot say what a panel shows, and draws the panel again once it can', async () => {
  await start()
  await show({ id: 'a', isKnown: false })
  for (const said of ['Panel a', 'Return', 'It is away']) expect(shows()).toContain(said)
  expect(shows()).not.toContain('Shows a')
  await show({ id: 'a', isKnown: true })
  expect(shows()).toContain('Shows a')
  expect(shows()).not.toContain('It is away')
})
