import type { SidebarGroup, SidebarSession } from '@floti/ui'

export const groupRow = (id: string, more: Partial<SidebarGroup> = {}): SidebarGroup => ({
  host: 'local', id, name: id, computer: null, sessions: 0, panels: 0, rows: [], ended: [], layout: [], needsYou: false, shown: false, away: false, ...more
})

export const sessionRow = (id: number, more: Partial<SidebarSession> = {}): SidebarSession => ({
  host: 'local', id: `session:${String(id)}`, name: `s${String(id)}`, project: 'cove', computer: null, kind: 'agent', backend: 'codex', state: 'idle',
  note: '', hint: '', outside: false, ended: false, away: false, shown: null, asks: [], drag: null, ...more
})
