import type { BackendDescriptor, Welcome } from './protocol'

/** The backend id the host knows Claude Code by. */
export const CLAUDE_CODE_BACKEND = 'claude-code'

/**
 * A descriptor as a host may send it: one before protocol 4.4 has no models,
 * effort levels or Auto.
 */
type DescriptorFromHost = Omit<BackendDescriptor, 'models' | 'efforts' | 'auto'> &
  Partial<Pick<BackendDescriptor, 'models' | 'efforts' | 'auto'>>

/**
 * A host's welcome with every backend's choices filled in: what an older host
 * did not say is no model to offer, no effort level and no Auto, so a reader
 * never meets a missing list.
 */
export function welcomeWithChoices(welcome: Omit<Welcome, 'backends'> & { backends: DescriptorFromHost[] }): Welcome {
  return { ...welcome, backends: welcome.backends.map(descriptorWithChoices) }
}

function descriptorWithChoices(backend: DescriptorFromHost): BackendDescriptor {
  return { ...backend, models: backend.models ?? [], efforts: backend.efforts ?? [], auto: backend.auto ?? false }
}
