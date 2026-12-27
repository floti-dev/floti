import { renderHook } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import type { PanelRef } from '@floti/core/types'
import type { PageRef } from './arrangements'
import { disposeShell } from './pterms'
import { useProjectShells } from './useProjectShells'

vi.mock('./pterms', () => ({ disposeShell: vi.fn(() => Promise.resolve()) }))

const alpha = { kind: 'project', path: '/work/alpha' } as const
const beta = { kind: 'project', path: '/work/beta', host: 'build-box' } as const

it('ends a project’s shell once no panel shows it, and leaves that of one whose page is open', () => {
  const { rerender } = renderHook(({ held, page }: { held: PanelRef[]; page: PageRef | null }) => useProjectShells(held, page), {
    initialProps: { held: [alpha, beta] as PanelRef[], page: null as PageRef | null }
  })
  rerender({ held: [alpha], page: null })
  expect(disposeShell).toHaveBeenCalledExactlyOnceWith('/work/beta', 'build-box')
  rerender({ held: [], page: alpha })
  expect(disposeShell).toHaveBeenCalledOnce()
})
