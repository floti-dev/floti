import { act, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { MenuLayerPort } from '@floti/ui'
import { LIST_AFTER_MS, PanelKeysHelp } from './PanelKeysHelp'

beforeEach(() => void vi.useFakeTimers())
afterEach(() => void vi.useRealTimers())

it('lists the keys only for who waits, over a web page too', () => {
  const close = vi.fn()
  const openKeys = vi.fn(() => ({ close }))
  const layer = { openKeys } as unknown as MenuLayerPort
  const { unmount } = render(<PanelKeysHelp panelKey="Ctrl+KeyB" panel="Clip editor" layer={layer} />)
  act(() => void vi.advanceTimersByTime(LIST_AFTER_MS - 1))
  expect(screen.queryByRole('status')).toBeNull()
  act(() => void vi.advanceTimersByTime(1))
  expect(screen.getByRole('status').textContent).toContain('Send to programCtrl+B')
  expect(openKeys).toHaveBeenCalledWith({ kind: 'keys', panelKey: 'Ctrl+KeyB', panel: 'Clip editor' }, expect.anything())
  unmount()
  expect(close).toHaveBeenCalledOnce()
})

it('lists only what needs no panel while there is none', () => {
  render(<PanelKeysHelp panelKey="Ctrl+Space" panel={null} layer={null} />)
  act(() => void vi.advanceTimersByTime(LIST_AFTER_MS))
  expect(screen.getAllByRole('term').map(({ textContent }) => textContent)).toEqual(['Switch session', 'Send to program', 'Cancel'])
})
