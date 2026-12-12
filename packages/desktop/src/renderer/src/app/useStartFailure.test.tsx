import { LOCAL_HOST_KEY } from '@floti/core/types'
import { act, renderHook } from '@testing-library/react'
import { useState } from 'react'
import { describe, expect, it } from 'vitest'
import { useStartFailure } from './useStartFailure'

/**
 * What a project's `+`, its right-click menu and its page's Start leave when
 * one fails: each start clears what the one before it left, whichever kind
 * that was.
 */

const SHOP = { path: 'C:\\work\\shop', name: 'shop' }

/** The hook over a stand-in for the session list's plain-start error (`useSessions`). */
function renderStarts() {
  return renderHook(() => {
    const [error, setError] = useState<string | null>(null)
    const starts = useStartFailure({ error, dismiss: () => setError(null) })
    return { starts, setPlainError: setError }
  })
}

describe('useStartFailure', () => {
  it('clears a failed pick when a plain start begins, so its success leaves nothing on the page or over the panes', () => {
    const { result } = renderStarts()
    act(() => result.current.starts.fail({ host: LOCAL_HOST_KEY, ...SHOP, text: 'codex is not installed.' }))
    expect(result.current.starts.textFor(LOCAL_HOST_KEY, SHOP.path)).toBe('codex is not installed.')

    act(() => result.current.starts.begin(SHOP))
    expect(result.current.starts.failure).toBeNull()
    expect(result.current.starts.textFor(LOCAL_HOST_KEY, SHOP.path)).toBeNull()
  })

  it('clears a failed plain start when a pick begins', () => {
    const { result } = renderStarts()
    act(() => result.current.starts.begin(SHOP))
    act(() => result.current.setPlainError('claude is not installed.'))
    expect(result.current.starts.failure).toEqual({ host: LOCAL_HOST_KEY, ...SHOP, text: 'claude is not installed.' })

    act(() => result.current.starts.begin())
    expect(result.current.starts.failure).toBeNull()
    expect(result.current.starts.textFor(LOCAL_HOST_KEY, SHOP.path)).toBeNull()
  })

  it('says a failure only on the page of the project and host it was in', () => {
    const { result } = renderStarts()
    act(() => result.current.starts.fail({ host: 'h1', path: '/srv/api', name: 'api', text: 'refused' }))
    expect(result.current.starts.textFor('h1', '/srv/api')).toBe('refused')
    expect(result.current.starts.textFor(LOCAL_HOST_KEY, '/srv/api')).toBeNull()
    expect(result.current.starts.textFor('h1', '/srv/web')).toBeNull()
  })

  it('dismisses both kinds at once', () => {
    const { result } = renderStarts()
    act(() => result.current.starts.begin(SHOP))
    act(() => result.current.setPlainError('claude is not installed.'))
    act(() => result.current.starts.dismiss())
    expect(result.current.starts.failure).toBeNull()
  })
})
