import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { AppSettings } from '@floti/core/types'
import { bridge } from '../bridge.testkit'
import { ShellWalkthrough } from './ShellWalkthrough'

vi.mock('../bridge', () => import('../bridge.testkit'))

/** Step 5 as the shell draws it in its main area: the last step. */

function renderStep() {
  const writes: Array<Partial<AppSettings>> = []
  const view = render(
    <ShellWalkthrough bridge={bridge} write={(patch) => writes.push(patch)} />
  )
  return { ...view, writes }
}

beforeEach(() => {
  bridge.reset()
  bridge.answer('walkthrough:open', () => undefined)
})

describe('the walkthrough in the shell', () => {
  it('tours the window at step 5, the last of five', () => {
    renderStep()
    expect(screen.getByRole('heading', { name: 'Around the window' })).toBeTruthy()
    expect(screen.getByText('Step 5 of 5')).toBeTruthy()
  })

  it.each(['Continue', 'Skip'])('marks the walkthrough done on %s', async (name) => {
    const { writes } = renderStep()
    await userEvent.click(screen.getByRole('button', { name }))
    expect(writes).toEqual([{ walkthrough: null }])
    expect(bridge.invoked('walkthrough:open')).toEqual([])
  })

  it('goes back from step 5 to step 4 in the setup window, which main opens again', async () => {
    const { writes } = renderStep()
    await userEvent.click(screen.getByRole('button', { name: 'Back' }))
    expect(bridge.invoked('walkthrough:open')).toEqual([{ step: 4 }])
    expect(writes).toEqual([])
  })
})
