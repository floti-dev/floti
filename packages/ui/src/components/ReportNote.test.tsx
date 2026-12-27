import { render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it } from 'vitest'
import { ReportNote } from './ReportNote'

describe('ReportNote', () => {
  const REPORT =
    'Two bugs in ledger.rs: a record with no start time passes the reuse guard (line 212), and a cleared conversation drops its pin (line 340).'

  it.each([['Reported done'], ['Reported stuck'], ['Note']])(
    'says %s and the report on one line, on a fill over an opaque ground',
    (label) => {
      const { container } = render(<ReportNote label={label} text={REPORT} />)
      const note = container.querySelector<HTMLElement>('[data-report-note]')!
      // The note is the one button, as the frame's `.b-rep` is.
      expect(note.tagName).toBe('BUTTON')
      // Behind it is the terminal's ground, dark in every theme: the fill is laid over the theme's own.
      expect(note.className).toContain('bg-surface')
      expect(note.className).toContain('from-fill-faint')
      expect(container.querySelector('[data-report-note-label]')?.textContent).toBe(label)
      const text = container.querySelector('[data-report-note-text]')!
      expect(text.textContent).toBe(REPORT)
      // On one line, cut short by the width of the card.
      expect(text.className).toContain('whitespace-nowrap')
      expect(text.className).toContain('text-ellipsis')
      expect(note.getAttribute('aria-expanded')).toBe('false')
    }
  )

  it('shows all of the report, wrapped with no height limit, when pressed, and folds it back to a line when pressed again', async () => {
    const { container } = render(<ReportNote label="Reported done" text={REPORT} />)
    const press = screen.getByRole('button', { name: /Reported done/ })
    const text = container.querySelector('[data-report-note-text]')!

    await userEvent.click(press)
    expect(press.getAttribute('aria-expanded')).toBe('true')
    expect(text.className).toContain('whitespace-normal')
    expect(text.className).not.toContain('whitespace-nowrap')
    // The frame's open note has no height limit and keeps no line breaks.
    expect(text.className).not.toMatch(/max-h|overflow-y|pre-wrap|break-words/)
    expect(text.textContent).toBe(REPORT)

    await userEvent.click(press)
    expect(press.getAttribute('aria-expanded')).toBe('false')
    expect(text.className).toContain('whitespace-nowrap')
  })

  it('is one button that carries its fill and its line below', () => {
    const { container } = render(<ReportNote label="Reported stuck" text={'Which table?\nA or B.\nI suggest A.'} />)
    const note = container.querySelector<HTMLElement>('[data-report-note]')!
    expect(note.className).toContain('border-b border-border')
    // Nothing wraps the button.
    expect(note.parentElement).toBe(container)
    const classes = [note, ...note.querySelectorAll('*')].map((element) => element.getAttribute('class') ?? '').join(' ')
    expect(classes).not.toMatch(/font-(semibold|bold|extrabold|black)/)
    expect(classes).not.toMatch(/#[0-9a-f]{3,8}/i)
  })
})

describe('ReportNote focus', () => {
  it('takes the page’s focus ring outside the note, not an inset one, and sits above the terminal that follows it', () => {
    const { container } = render(<ReportNote label="Reported done" text="Tests pass." />)
    const note = container.querySelector<HTMLElement>('[data-report-note]')!
    // No utility sets the ring: the global `:focus-visible` (2px accent at 2px offset) does.
    expect(note.className).not.toMatch(/outline|ring-/)
    // A positioned terminal after the note would paint over the ring's lower edge.
    expect(note.className).toContain('relative')
    expect(note.className).toContain('z-[1]')
  })
})
