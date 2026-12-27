import { Artifacts } from '../artifacts/artifacts'
import type { HostsRuntime } from '../runtime/types'
import { clock } from '../session/clock'
import { artifactLists, artifactPages } from './storage'

/** Follows the artifacts of every host. Called once. */
export const startArtifacts = ({ hosts }: HostsRuntime): Artifacts =>
  new Artifacts(hosts, { clock, lists: artifactLists, pages: artifactPages })
