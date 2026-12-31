import type { BackendDescriptor, Welcome } from './protocol'

export { CLAUDE_CODE_BACKEND } from '@floti/core/types'

/**
 * A descriptor as a host may send it: one before protocol 4.4 has no models,
 * effort levels or Auto, one before 4.5 does not say whether its sandbox
 * runs what stays in the workspace, one before 4.6 names no resume
 * command, one before 4.7 no levels per model, and one before 4.48 does not
 * say whether it runs on local models.
 */
type Optional = 'models' | 'efforts' | 'modelEfforts' | 'auto' | 'sandboxRunsWorkspaceActions' | 'resumeCommand' | 'localModels'
type DescriptorFromHost = Omit<BackendDescriptor, Optional> & Partial<Pick<BackendDescriptor, Optional>>

/**
 * A host's welcome with every backend's choices filled in: what an older host
 * did not say is no model to offer, no effort level, no Auto and a backend
 * that asks about each action, so a reader never meets a missing list.
 */
export function welcomeWithChoices(welcome: Omit<Welcome, 'backends'> & { backends: DescriptorFromHost[] }): Welcome {
  return { ...welcome, backends: welcome.backends.map(descriptorWithChoices) }
}

function descriptorWithChoices(backend: DescriptorFromHost): BackendDescriptor {
  return {
    ...backend,
    models: backend.models ?? [],
    efforts: backend.efforts ?? [],
    modelEfforts: backend.modelEfforts ?? {},
    auto: backend.auto ?? false,
    sandboxRunsWorkspaceActions: backend.sandboxRunsWorkspaceActions ?? false,
    resumeCommand: backend.resumeCommand ?? null,
    localModels: backend.localModels ?? false
  }
}
