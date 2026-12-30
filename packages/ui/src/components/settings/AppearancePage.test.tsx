import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { BUILTIN_THEMES, CORNER_RADIUS } from '@floti/core/types'
import { choice, renderSettings, settingsData, showing, theme } from './settings.testkit'

const { appearance: APPEARANCE, themes: LISTING } = settingsData()
const card = (name: RegExp): HTMLElement => within(screen.getByRole('radiogroup', { name: 'Theme' })).getByRole('radio', { name })
const follow = (): HTMLElement => screen.getByRole('switch', { name: 'Match system appearance' })

describe('Settings > Appearance', () => {
  it('writes the picked theme into its kind’s slot and shows that kind', async () => {
    const { props } = renderSettings()
    await userEvent.click(card(/^Daylight/))
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ themeLight: 'daylight', theme: 'light' })
    await userEvent.click(card(/^Graphite/))
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ themeDark: 'graphite', theme: 'dark' })
  })

  it('marks the theme main says is on screen, not the one the slot names', () => {
    // The dark slot names a theme file that has gone, so main resolved the
    // built-in standing in for it.
    renderSettings({ appearance: { ...APPEARANCE, themeDark: 'ink' } })
    expect([/^Nocturne/, /^Graphite/, /^Daylight/].map((name) => card(name).getAttribute('aria-checked'))).toEqual(['true', 'false', 'false'])
  })

  it('matches the system: writes system, records a card in its slot only, and tags each slot’s card', async () => {
    const { props, rerender } = renderSettings()
    expect(follow().getAttribute('aria-checked')).toBe('false')
    expect(card(/^Nocturne/).textContent).not.toContain('Dark')
    await userEvent.click(follow())
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ theme: 'system' })

    rerender({ appearance: { ...APPEARANCE, theme: 'system' }, themeState: showing(theme('nocturne'), 'system') })
    expect(follow().getAttribute('aria-checked')).toBe('true')
    const slots = [...document.querySelectorAll('[data-settings-theme-slot]')].map((tag) => tag.closest('[role=radio]')?.textContent)
    expect(slots).toEqual(['NocturneDark', 'DaylightLight'])
    await userEvent.click(card(/^Graphite/))
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ themeDark: 'graphite' })
    // Turning it off pins the kind on screen, so the click changes nothing visible.
    await userEvent.click(follow())
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ theme: 'dark' })
  })

  it('names a theme file that could not be read, and draws no card for it', () => {
    renderSettings({ themes: { ...LISTING!, errors: [{ file: 'midnight.json', message: 'Unexpected end of JSON input' }] } })
    expect(screen.getByText('midnight.json')).toBeTruthy()
    expect(screen.getByText('Unexpected end of JSON input')).toBeTruthy()
    expect(within(screen.getByRole('radiogroup', { name: 'Theme' })).getAllByRole('radio')).toHaveLength(BUILTIN_THEMES.length)
  })

  it('under Custom themes, duplicates the theme on screen and opens the folder', async () => {
    const { props } = renderSettings({ themeState: showing(theme('graphite')) })
    expect(screen.queryByRole('button', { name: 'Open folder' })).toBeNull()
    await userEvent.click(screen.getByRole('button', { name: 'Custom themes' }))
    await userEvent.click(screen.getByRole('button', { name: 'Duplicate Graphite' }))
    expect(props.onDuplicateTheme).toHaveBeenCalledWith('graphite')
    await userEvent.click(screen.getByRole('button', { name: 'Open folder' }))
    expect(props.onOpenThemesFolder).toHaveBeenCalledTimes(1)
  })

  it('steps the panel spacing and the corner radius one pixel at a time, within their range, and takes a typed one', async () => {
    const { props } = renderSettings({ appearance: { ...APPEARANCE, paneGap: 6, cornerRadius: CORNER_RADIUS.max } })
    await userEvent.click(screen.getByRole('button', { name: 'Increase panel spacing' }))
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ paneGap: 7 })
    await userEvent.click(screen.getByRole('button', { name: 'Decrease panel spacing' }))
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ paneGap: 5 })
    expect(screen.getByRole('button', { name: 'Increase corner radius' })).toHaveProperty('disabled', true)
    const radius = screen.getByRole('textbox', { name: 'Corner radius' })
    await userEvent.clear(radius)
    await userEvent.type(radius, '4{Enter}')
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ cornerRadius: 4 })
  })

  it('writes density and accent, and the theme’s own accent clears the choice', async () => {
    const { props, rerender } = renderSettings()
    await choice('List and header spacing').pick('Compact')
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ density: 'compact' })
    await choice('Accent color').pick('Teal')
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ accentColor: '#4fc3b4' })
    rerender({ appearance: { ...APPEARANCE, accentColor: '#4fc3b4' } })
    expect(choice('Accent color').chosen).toBe('Teal')
    await choice('Accent color').pick('Theme default')
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ accentColor: null })
  })

  it('writes what the user’s messages stand on: gray, a swatch, or the theme’s own', async () => {
    const { props, rerender } = renderSettings()
    expect(choice('Your chat messages').chosen).toBe('Theme default')
    await choice('Your chat messages').pick('Teal')
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ messageColor: '#4fc3b4' })
    await choice('Your chat messages').pick('Gray')
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ messageColor: 'grey' })
    rerender({ appearance: { ...APPEARANCE, messageColor: 'grey' } })
    expect(choice('Your chat messages').chosen).toBe('Gray')
    await choice('Your chat messages').pick('Theme default')
    expect(props.onAppearanceChange).toHaveBeenLastCalledWith({ messageColor: null })
  })
})
