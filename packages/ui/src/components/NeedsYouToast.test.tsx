import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { overlayOpen } from '../lib/overlay'
import { AwayList, type AwayRowView } from './AwayList'
import { NeedsYouToast, type NeedsYouToastProps } from './NeedsYouToast'

/** The needs-you toast and While you were away: what each names, offers, and calls. */

function toast(overrides: Partial<NeedsYouToastProps> = {}): NeedsYouToastProps {
  return {
    name: 'worker-2',
    detail: 'It is waiting on a permission prompt. Started by api-refactor.',
    onShow: vi.fn(),
    onClose: vi.fn(),
    ...overrides
  }
}

describe('the needs-you toast', () => {
  it('S10: names the child, what it waits on and who started it, and offers Show', async () => {
    const props = toast()
    render(<NeedsYouToast {...props} />)
    const status = screen.getByRole('status')
    expect(status.textContent).toContain('worker-2 needs you')
    expect(status.textContent).toContain(
      'It is waiting on a permission prompt. Started by api-refactor.'
    )
    await userEvent.click(screen.getByRole('button', { name: 'Show' }))
    expect(props.onShow).toHaveBeenCalledTimes(1)
  })

  it('S10: is 330px wide', () => {
    render(<NeedsYouToast {...toast()} />)
    expect(screen.getByRole('status').className).toContain('w-[330px]')
  })

  it('S15: the away list is 372px wide', () => {
    render(<AwayList host='this PC' rows={[]} onClose={vi.fn()} />)
    expect(document.querySelector('[data-away-list]')?.className).toContain('w-[372px]')
  })

  it('has a close button, and is not an overlay: a browser view is not stood down for it', async () => {
    const props = toast()
    render(<NeedsYouToast {...props} />)
    expect(overlayOpen()).toBe(false)
    await userEvent.setup().click(screen.getByRole('button', { name: 'Close notification' }))
    expect(props.onClose).toHaveBeenCalledTimes(1)
  })
})

const NO_ACTIONS = { show: vi.fn(), dismiss: vi.fn(), dismissError: vi.fn() }

const rowsOf = (actions: typeof NO_ACTIONS): AwayRowView[] => [
  {
    key: 'a',
    tone: 'needs',
    title: 'worker-2 needs you',
    detail: 'Waiting on a permission prompt since 03:12. Started by api-refactor, which was told.',
    actions: [
      { label: 'Show', onPress: actions.show }
    ]
  },
  {
    key: 'b',
    tone: 'needs',
    title: 'api-refactor was refused a start',
    detail: 'The limit of 4 starts per parent holds.',
    actions: [{ label: 'Dismiss', onPress: actions.dismiss }]
  },
  {
    key: 'c',
    tone: 'danger',
    title: 'docs-check ended in error',
    detail: 'It exited with code 3.',
    actions: [{ label: 'Dismiss', onPress: actions.dismissError }]
  }
]

describe('While you were away', () => {
  it('S15: lists each notice with what it is about, Show for a child that needs you and Dismiss for a refused start or an error', async () => {
    const actions = { show: vi.fn(), dismiss: vi.fn(), dismissError: vi.fn() }
    render(<AwayList host="home-server" rows={rowsOf(actions)} onClose={vi.fn()} />)
    const list = screen.getByRole('region', { name: 'While you were away' })
    expect(list.textContent).toContain('While you were away on home-server')
    const rows = [...list.querySelectorAll('[data-away-row]')]
    expect(rows.map((each) => each.getAttribute('data-away-row'))).toEqual(['a', 'b', 'c'])
    expect(rows[0]!.textContent).toContain('worker-2 needs you')
    expect(rows[0]!.textContent).toContain('since 03:12')
    expect([...rows[0]!.querySelectorAll('button')].map((b) => b.textContent)).toEqual(['Show'])
    expect([...rows[1]!.querySelectorAll('button')].map((b) => b.textContent)).toEqual(['Dismiss'])
    expect([...rows[2]!.querySelectorAll('button')].map((b) => b.textContent)).toEqual(['Dismiss'])

    const user = userEvent.setup()
    await user.click(rows[0]!.querySelectorAll('button')[0]!)
    await user.click(rows[1]!.querySelector('button')!)
    await user.click(rows[2]!.querySelector('button')!)
    expect(actions.show).toHaveBeenCalledTimes(1)
    expect(actions.dismiss).toHaveBeenCalledTimes(1)
    expect(actions.dismissError).toHaveBeenCalledTimes(1)
  })

  it('S15: the close button closes the list, and the list is not an overlay', async () => {
    const onClose = vi.fn()
    render(<AwayList host="home-server" rows={rowsOf(NO_ACTIONS)} onClose={onClose} />)
    expect(overlayOpen()).toBe(false)
    await userEvent.setup().click(screen.getByRole('button', { name: 'Close list' }))
    expect(onClose).toHaveBeenCalledTimes(1)
  })
})
