import { expect, it } from 'vitest'
import { SESSION_VIEWS_MAX, sessionViewKey, withSessionView, type AppSettings } from './types'

it('keeps the view chosen for each session, and lets the oldest go', () => {
  let views: AppSettings['sessionViews'] = {}
  for (let id = 0; id < SESSION_VIEWS_MAX; id++) views = withSessionView(views, sessionViewKey('local', id), 'chat')
  // Chosen again, it is the newest.
  views = withSessionView(views, 'local/0', 'terminal')
  views = withSessionView(views, 'studio/0', 'chat')
  expect(Object.keys(views)).toHaveLength(SESSION_VIEWS_MAX)
  expect(views).toMatchObject({ 'local/0': 'terminal', 'studio/0': 'chat' })
  expect(views).not.toHaveProperty('local/1')
})
