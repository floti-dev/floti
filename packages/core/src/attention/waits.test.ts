import { expect, it } from 'vitest'
import { waitsOnLine } from './waits'

it('names what a session waits on, or repeats the agent', () => {
  expect(['permission prompt', 'question', 'sign-in', 'dialog open', 'Pick a branch.'].map(waitsOnLine)).toEqual([
    'Waiting on a permission prompt',
    'Waiting on a question',
    'Waiting on a sign-in',
    'Dialog open',
    'Pick a branch'
  ])
})
