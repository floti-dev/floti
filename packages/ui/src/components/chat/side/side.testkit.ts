import { vi } from 'vitest'
import type { Capsule } from '../../panels/types'
import type { SideActs, SideHolds } from './sections'

export const child = (id: number, more: Partial<Capsule> = {}): Capsule => ({
  id,
  name: `worker-${String(id)}`,
  backend: 'claude-code',
  state: 'busy',
  below: null,
  doing: null,
  age: '4m',
  request: null,
  open: false,
  ...more
})

export const holds = (more: Partial<SideHolds> = {}): SideHolds => ({
  todos: [],
  files: [],
  allFiles: true,
  artifacts: [],
  pages: [],
  panels: [],
  runs: [],
  children: [],
  asks: [],
  ...more
})

export const acts = () =>
  ({
    onAnswer: vi.fn(),
    onOpenArtifact: vi.fn(),
    onOpenPage: vi.fn(),
    onOpenPanel: vi.fn(),
    onOpenPort: vi.fn()
  }) satisfies SideActs
