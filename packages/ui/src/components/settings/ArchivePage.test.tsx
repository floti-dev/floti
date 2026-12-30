import { screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import type { ArchiveStats } from '@floti/core'
import type { SettingsPaneProps } from './data'
import { BUILDBOX_AWAY, fact, group, renderSettings } from './settings.testkit'

const MB = 1024 * 1024
const GB = 1024 * MB

const stats = (overrides: Partial<ArchiveStats> = {}): ArchiveStats => ({
  sessions: 3,
  evictedSessions: 2,
  messages: 41,
  rawBytes: 9 * MB,
  storedBytes: 3 * MB,
  maxBytes: 256 * MB,
  oldestAt: null,
  newestAt: null,
  ...overrides
})
const show = (overrides: Partial<SettingsPaneProps> = {}) =>
  renderSettings({ section: 'archive', archiveStats: stats(), transcriptArchiveMaxBytes: 256 * MB, ...overrides })
const limit = (): HTMLSelectElement => screen.getByRole('combobox', { name: 'Archive size limit' })

describe('Settings > Sessions > Session archive', () => {
  it('states the sessions, messages, stored bytes, removed count and limit it was given', () => {
    show()
    expect(screen.getByText('3 conversations')).toBeTruthy()
    expect(['Sessions', 'Messages', 'Space used', 'Sessions removed'].map((label) => fact(label))).toEqual(['3', '41', '3 MB of 256 MB (1.2%)', '2'])
    expect(limit().selectedOptions[0]?.textContent).toBe('256 MB')
  })

  it('counts one in the singular, and thousands with separators', () => {
    const { rerender } = show({ archiveStats: stats({ sessions: 1 }) })
    expect(screen.getByText('1 conversation')).toBeTruthy()
    rerender({ archiveStats: stats({ sessions: 1200, messages: 45_000 }) })
    expect(fact('Messages')).toBe((45_000).toLocaleString())
  })

  it('gives a small archive two significant figures rather than calling it nothing', () => {
    show({ archiveStats: stats({ storedBytes: 1_540_000, maxBytes: GB }), transcriptArchiveMaxBytes: GB })
    expect(fact('Space used')).toBe('1.5 MB of 1 GB (0.14%)')
  })

  it('tells an archive not read yet from one that holds nothing', () => {
    const { rerender } = show({ archiveStats: null })
    expect(screen.getByText('Loading…')).toBeTruthy()
    rerender({ archiveStats: stats({ sessions: 0, evictedSessions: 0, messages: 0, storedBytes: 0 }) })
    expect(screen.getByText('No saved conversations')).toBeTruthy()
    expect(fact('Space used')).toBe('0 B of 256 MB (0%)')
  })

  it('writes the limit the user picks, and shows one outside those offered as it is', async () => {
    const { props, rerender } = show()
    await userEvent.selectOptions(limit(), '1 GB')
    expect(props.onTranscriptArchiveMaxBytesChange).toHaveBeenCalledWith(GB)
    rerender({ transcriptArchiveMaxBytes: 5000 })
    expect(limit().selectedOptions[0]?.textContent).toBe('4.9 KB')
    expect([...limit().options].map((option) => option.textContent)).toEqual(['4.9 KB', '256 MB', '512 MB', '1 GB', '2 GB', '4 GB', '8 GB'])
  })

  it('shows the archive of a computer out of reach as Unknown, never what it last said', () => {
    show({ host: BUILDBOX_AWAY })
    const archive = within(group('Session archive'))
    expect(archive.getAllByText('Unknown')).toHaveLength(2)
    expect(archive.queryByText('Space used')).toBeNull()
    expect(archive.queryByRole('combobox')).toBeNull()
  })
})
