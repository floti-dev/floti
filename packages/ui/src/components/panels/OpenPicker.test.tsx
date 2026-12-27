import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { OpenPicker, type OpenPickerProps, type PickerItem, type PickerSection } from './OpenPicker'

const item = (id: string, more: Partial<PickerItem> = {}): PickerItem => ({ id, name: id, icon: { kind: 'file' }, kind: 'File', ...more })
const RECENT: PickerSection = { label: 'Recent', items: [item('notes.md'), item('payroll', { kind: 'Session' })] }
const NEW: PickerSection = { label: 'New', items: [item('terminal', { unavailable: 'No folder' }), item('page')] }

function show(more: Partial<OpenPickerProps> = {}) {
  const props: OpenPickerProps = {
    label: 'Open beside',
    find: (typed) =>
      typed === '' ? [RECENT, NEW] : [{ label: null, items: [...RECENT.items, ...NEW.items].filter(({ name }) => name.startsWith(typed)) }],
    onOpen: vi.fn(),
    onDismiss: vi.fn(),
    ...more
  }
  return { ...props, ...render(<OpenPicker {...props} />) }
}

const current = (): string | null => screen.getByRole('option', { selected: true }).getAttribute('data-picker-item')

it('has the keyboard in its field, and opens the best of what is typed on Enter', async () => {
  const { onOpen } = show()
  await userEvent.keyboard('pa{Enter}')
  expect(onOpen).toHaveBeenCalledWith(expect.objectContaining({ id: 'payroll' }))
})

it('walks every section with the arrows and round its ends, and opens nothing that cannot be', async () => {
  const { onOpen } = show()
  expect(screen.getByRole('group', { name: 'Recent' })).toBeTruthy()
  expect(current()).toBe('notes.md')
  await userEvent.keyboard('{ArrowUp}')
  expect(current()).toBe('page')
  await userEvent.keyboard('{ArrowUp}{Enter}')
  expect(current()).toBe('terminal')
  expect(onOpen).not.toHaveBeenCalled()
  await userEvent.click(screen.getByRole('option', { name: 'payroll, Session' }))
  expect(onOpen).toHaveBeenCalledWith(expect.objectContaining({ id: 'payroll' }))
})

it('stays on the row the arrows went to while more is read above it', async () => {
  const { rerender, onOpen, onDismiss } = show({ reading: 'Reading files' })
  screen.getByText('Reading files')
  await userEvent.keyboard('{ArrowDown}')
  rerender(
    <OpenPicker label="Open beside" find={() => [{ label: null, items: [item('new'), ...RECENT.items] }]} onOpen={onOpen} onDismiss={onDismiss} />
  )
  expect(current()).toBe('payroll')
})

it('says there is nothing for what is typed, and closes on Escape', async () => {
  const { onDismiss, onOpen } = show()
  await userEvent.keyboard('zz{Enter}')
  screen.getByText('No results')
  expect(onOpen).not.toHaveBeenCalled()
  await userEvent.keyboard('{Escape}')
  expect(onDismiss).toHaveBeenCalledOnce()
})
