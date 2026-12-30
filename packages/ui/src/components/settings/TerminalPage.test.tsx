import { screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { choice, renderSettings, settingsData } from './settings.testkit'

const { terminal: TERMINAL } = settingsData()

/**
 * A machine with "Fira Code" installed and nothing else past the fallbacks: a
 * family that resolves changes the width a probe string measures at, and one
 * that does not leaves the fallback's width alone.
 */
const INSTALLED: Record<string, number> = { 'Fira Code': 640 }
const FALLBACK: Record<string, number> = { monospace: 600, serif: 520, 'sans-serif': 540 }

beforeEach(() => {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation(function () {
    const context = {
      font: '',
      measureText(): TextMetrics {
        const family = /"([^"]+)"/.exec(context.font)?.[1]
        const fallback = context.font.split(',').at(-1)?.trim().split(' ').at(-1) ?? ''
        const width = (family !== undefined ? INSTALLED[family] : undefined) ?? FALLBACK[fallback] ?? 0
        return { width } as TextMetrics
      }
    }
    return context as unknown as CanvasRenderingContext2D
  } as unknown as HTMLCanvasElement['getContext'])
})

afterEach(() => {
  vi.restoreAllMocks()
})

const font = (): HTMLElement => screen.getByRole('textbox', { name: 'Font' })

describe('Settings > Terminal', () => {
  it('commits a font family on Enter, and drops an edit on Escape', async () => {
    const { props } = renderSettings({ section: 'terminal' })
    await userEvent.type(font(), '  Fira Code {Enter}')
    expect(props.onTerminalChange).toHaveBeenLastCalledWith({ terminalFontFamily: 'Fira Code' })
    await userEvent.type(font(), 'Iosevka{Escape}')
    expect(font()).toHaveProperty('value', '')
    expect(props.onTerminalChange).toHaveBeenCalledTimes(1)
  })

  it('goes back to the default fonts from a chosen family, and offers that only then', async () => {
    const { props, rerender } = renderSettings({ section: 'terminal', terminal: { ...TERMINAL, terminalFontFamily: 'Fira Code' } })
    await userEvent.click(screen.getByRole('button', { name: 'Use default' }))
    expect(props.onTerminalChange).toHaveBeenCalledWith({ terminalFontFamily: null })
    rerender({ terminal: TERMINAL })
    expect(screen.queryByRole('button', { name: 'Use default' })).toBeNull()
    expect(font()).toHaveProperty('value', '')
  })

  it('names a family this machine does not have, and says nothing of one it does', () => {
    const { rerender } = renderSettings({ section: 'terminal', terminal: { ...TERMINAL, terminalFontFamily: 'Nonesuch Mono' } })
    expect(screen.getByText('Using default fonts until you install Nonesuch Mono.')).toBeTruthy()
    rerender({ terminal: { ...TERMINAL, terminalFontFamily: 'Fira Code' } })
    expect(screen.queryByText(/until you install/)).toBeNull()
  })

  it('writes size, cursor, blink, smoothing and lines kept from their controls', async () => {
    const { props } = renderSettings({ section: 'terminal' })
    await userEvent.click(screen.getByRole('button', { name: 'Increase font size' }))
    await choice('Cursor shape').pick('Bar')
    await userEvent.click(screen.getByRole('switch', { name: 'Blink cursor' }))
    await choice('Text smoothing').pick('Gray')
    const lines = screen.getByRole('textbox', { name: 'Lines kept per terminal' })
    await userEvent.clear(lines)
    await userEvent.type(lines, '100{Enter}')
    expect(vi.mocked(props.onTerminalChange).mock.calls).toEqual([
      [{ terminalFontSize: 15 }],
      [{ terminalCursorStyle: 'bar' }],
      [{ terminalCursorBlink: false }],
      [{ terminalTextSmoothing: 'gray' }],
      // Below the floor, so it lands on the floor.
      [{ terminalScrollback: 500 }]
    ])
  })

  it('offers no text smoothing on a Mac, whose text is always gray', () => {
    vi.spyOn(window.navigator, 'platform', 'get').mockReturnValue('MacIntel')
    renderSettings({ section: 'terminal' })
    expect(screen.queryByRole('radiogroup', { name: 'Text smoothing' })).toBeNull()
  })
})
