import { render } from '@testing-library/react'
import { expect, it } from 'vitest'
import { Facts } from './Facts'

it('says what is known, each by itself with no mark between, and all of it under the pointer', () => {
  const { container } = render(<Facts facts={['Codex', null, '', { says: 'main', icon: <svg /> }, undefined, 'lead']} />)
  expect([...container.querySelectorAll('[data-fact]')].map((fact) => fact.textContent)).toEqual(['Codex', 'main', 'lead'])
  expect(container.textContent).toBe('Codex main lead')
  expect(container.firstElementChild?.getAttribute('title')).toBe('Codex, main, lead')
})

it('is nothing where nothing is known', () => {
  expect(render(<Facts facts={[null, '']} />).container.innerHTML).toBe('')
})
