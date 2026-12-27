import { renderHook } from '@testing-library/react'
import { expect, it, vi } from 'vitest'
import { EMPTY_ARRANGEMENT } from '@floti/core/types'
import { useGroupResume } from './useGroupResume'

const ended = [{ panel: 4, id: 12, name: 'payroll', conversation: 'c12', backend: 'codex' }]

function start(problem: string | null) {
  const deps = {
    resume: { exclusive: <T,>(_: string, run: () => Promise<T>): Promise<T> => run(), resumeOn: vi.fn(() => Promise.resolve(problem)) },
    groups: { show: vi.fn(), inside: () => ({ sessions: [], panels: 0, ended, arrangement: EMPTY_ARRANGEMENT }) },
    grid: vi.fn(),
    adopt: vi.fn(),
    warn: vi.fn(),
    onProblem: vi.fn()
  }
  return { deps, resume: renderHook(() => useGroupResume(deps)).result.current }
}

it('shows the group and resumes the session in the row it ended in', () => {
  const { deps, resume } = start(null)
  resume('local', 'g', 4)
  expect(deps.groups.show).toHaveBeenCalledWith('local', 'g')
  expect(deps.resume.resumeOn).toHaveBeenCalledWith('local', 'c12', undefined, expect.objectContaining({ ended: 12 }))
})

it('says why one could not be resumed, and does nothing for a panel that is no more', async () => {
  const { deps, resume } = start('The folder is gone.')
  resume('local', 'g', 9)
  expect(deps.resume.resumeOn).not.toHaveBeenCalled()
  resume('local', 'g', 4)
  await vi.waitFor(() => expect(deps.onProblem).toHaveBeenCalledWith('The folder is gone.'))
})
