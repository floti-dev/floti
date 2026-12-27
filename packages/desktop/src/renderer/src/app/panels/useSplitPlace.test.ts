import { renderHook } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import { arrangementOf, sessionRef, type PanelRef } from '@floti/core/types'
import { useSplitPlace } from './useSplitPlace'

const FILE: PanelRef = { kind: 'file', root: '/work', path: '/work/a.ts' }
const HERE = { host: 'local' }

it('puts the next panel that takes the keyboard where it was asked for, once', () => {
  const open = vi.fn()
  const { result, rerender } = renderHook(({ session }) => useSplitPlace(arrangementOf(sessionRef(session)), open), { initialProps: { session: 1 } })
  result.current.next('bottom')
  const quiet = { ...HERE, focus: false }
  result.current.open(FILE, quiet)
  expect(open).toHaveBeenLastCalledWith(FILE, quiet)
  result.current.open(FILE, HERE)
  expect(open).toHaveBeenLastCalledWith(FILE, { ...HERE, at: { beside: 'session:1', edge: 'bottom' } })
  result.current.open(FILE, HERE)
  expect(open).toHaveBeenLastCalledWith(FILE, HERE)

  // Not once the keyboard has gone to another panel, nor when it was given up.
  result.current.next('right')
  rerender({ session: 2 })
  result.current.open(FILE, HERE)
  expect(open).toHaveBeenLastCalledWith(FILE, HERE)
  result.current.next('apart')
  result.current.open(FILE, HERE)
  expect(open).toHaveBeenLastCalledWith(FILE, { ...HERE, apart: true })
  result.current.next('right')
  result.current.next(null)
  result.current.open(FILE, HERE)
  expect(open).toHaveBeenLastCalledWith(FILE, HERE)
})
