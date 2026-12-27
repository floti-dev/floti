import { expect, it } from 'vitest'
import type { SessionPort } from '@floti/core/types'
import type { Capsule } from '@floti/ui'
import { runsOf, type RunsFrom, type Tasks } from './sideRuns'

const port = (at: number, pid: number, process = 'node.exe'): SessionPort => ({ port: at, pid, process, addresses: ['127.0.0.1'] })
const command = (id: number, name: string, more: Partial<Capsule> = {}): Capsule => ({
  id,
  name,
  backend: null,
  state: 'running',
  below: null,
  doing: null,
  age: '4m',
  request: null,
  open: false,
  ...more
})
const task = (id: string, name: string, kind: 'command' | 'agent' = 'command'): NonNullable<Tasks>[number] => ({ id, kind, name, nameIsCommandLine: true, startedAtMs: 0 })
const runs = (more: Partial<RunsFrom>) =>
  runsOf({ session: { id: 1 }, commands: [], tasks: [], resources: new Map(), clock: 65_000, isOpen: () => false, ...more }).map(({ name, port: at, child, age }) => [name, at?.port ?? null, child, age])

it('puts a server on the row of the command that serves it', () => {
  const resources = new Map([
    [1, { rootPid: 10, ports: [port(3000, 11)] }],
    [2, { rootPid: 20, ports: [port(5173, 21), port(5174, 21), port(60_001, 21)] }]
  ])
  expect(runs({ commands: [command(2, 'pnpm dev')], tasks: [task('t', 'node server.js')], resources })).toEqual([
    ['pnpm dev', 5173, 2, '4m'],
    ['node.exe', 5174, null, null],
    ['node server.js', 3000, null, '1m']
  ])
})

it('gives a server a row of its own where two commands could serve it', () => {
  const resources = new Map([[1, { rootPid: 10, ports: [port(3000, 11)] }]])
  expect(runs({ tasks: [task('a', 'one'), task('b', 'two')], resources }).map(([name, at]) => [name, at])).toEqual([
    ['one', null],
    ['two', null],
    ['node.exe', 3000]
  ])
})

it('has the file a task writes to, where the host names one, and says when it is on show', () => {
  const tasks = [{ ...task('a', 'one'), output: '/tmp/a.output' }, { ...task('b', 'two'), output: '/tmp/b.output' }, task('c', 'Explore', 'agent')]
  const shown = runsOf({ session: { id: 1 }, commands: [command(2, 'pnpm dev')], tasks, resources: new Map(), clock: 0, isOpen: (path) => path === '/tmp/b.output' })
  expect(shown.map(({ name, output, open }) => [name, output, open])).toEqual([
    ['pnpm dev', null, false],
    ['one', '/tmp/a.output', false],
    ['two', '/tmp/b.output', true],
    ['Explore', null, false]
  ])
})

it('takes no port of the agent for a dev server, nor one of a command that ended', () => {
  const resources = new Map([
    [1, { rootPid: 10, ports: [port(4000, 11)] }],
    [2, { rootPid: 20, ports: [port(5173, 21)] }]
  ])
  expect(runs({ tasks: null, resources })).toEqual([])
  expect(runs({ tasks: [task('a', 'Explore', 'agent')], resources }).map(([, at]) => at)).toEqual([null])
  const itself = new Map([[1, { rootPid: 10, ports: [port(4000, 10)] }]])
  expect(runs({ tasks: [task('a', 'one')], resources: itself }).map(([, at]) => at)).toEqual([null])
  expect(runs({ commands: [command(2, 'pnpm dev', { state: 'failed', doing: 'exited with code 1' })], resources }).map(([, at]) => at)).toEqual([null])
})
