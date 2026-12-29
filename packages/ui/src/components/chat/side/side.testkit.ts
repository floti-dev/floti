import { vi } from 'vitest'
import type { Capsule } from '../../panels/types'
import type { SideActs, SideFile, SideHolds } from './sections'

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

export const file = (path: string, more: Partial<SideFile> = {}): SideFile => ({
  key: `/work/${path}`,
  path,
  added: 1,
  removed: 0,
  deleted: false,
  child: null,
  hasEdits: true,
  open: false,
  ...more
})

export const holds = (more: Partial<SideHolds> = {}): SideHolds => ({
  todos: [],
  files: [],
  allFiles: true,
  unread: 0,
  artifacts: [],
  pages: [],
  linked: [],
  runs: [],
  children: [],
  asks: [],
  ...more
})

export const acts = () =>
  ({
    onOpenEdits: vi.fn(),
    onAnswer: vi.fn(),
    onOpenArtifact: vi.fn(),
    onOpenPage: vi.fn(),
    onOpenPort: vi.fn(),
    onOpenLinked: vi.fn(),
    onTakeLinked: vi.fn()
  }) satisfies SideActs
