import { Segments } from '../components/Segments'

export type SessionView = 'chat' | 'terminal'

const VIEWS = [
  { id: 'chat', name: 'Chat', icon: 'chat' },
  { id: 'terminal', name: 'Terminal', icon: 'terminal' }
] as const

/** The two ways to look at a session, in its header. */
export function ViewSwitch({ view, onChange }: { view: SessionView; onChange: (view: SessionView) => void }) {
  return <Segments label="View" options={VIEWS} chosen={view} onChoose={(id) => onChange(id as SessionView)} />
}
