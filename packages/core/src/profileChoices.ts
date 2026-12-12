import { CLAUDE_CODE_BACKEND } from './hostAgents'
import type { EffortLevel, Profile } from './types'

/**
 * A profile's model and effort belong to a backend. Each backend's are kept
 * under its id (`Profile.models`, `Profile.efforts`), and a launch takes the
 * entry of the backend it runs on and no other: one provider's model never
 * reaches another provider's CLI, and switching a profile to another backend
 * and back finds each one's choices where they were.
 */

/** A model and an effort, as a launch on one backend takes them. */
export interface BackendChoices {
  model: string | null
  effort: EffortLevel | null
}

/**
 * The backend a profile is its own: the one it names, else Claude Code, which
 * ran every profile before profiles named one.
 */
export function profileBackend(profile: Pick<Profile, 'backend'>): string {
  return profile.backend?.trim() || CLAUDE_CODE_BACKEND
}

/** `map`'s entry for `backend`, its id compared without case. */
export function entryFor<T>(map: Readonly<Record<string, T>>, backend: string): T | undefined {
  if (Object.hasOwn(map, backend)) return map[backend]
  const wanted = backend.toLowerCase()
  const key = Object.keys(map).find((each) => each.toLowerCase() === wanted)
  return key === undefined ? undefined : map[key]
}

/** What `profile` gives a launch on `backend`: that backend's model and effort, or none. */
export function profileChoices(
  profile: Pick<Profile, 'models' | 'efforts'> | null,
  backend: string | null
): BackendChoices {
  if (profile === null || backend === null) return { model: null, effort: null }
  return {
    model: entryFor(profile.models, backend)?.trim() || null,
    effort: entryFor(profile.efforts, backend) ?? null
  }
}

/**
 * `map` with `backend`'s entry set to `value`, or taken out for none: a
 * cleared choice stays cleared, and the other backends' are kept.
 */
export function withEntry<T>(map: Readonly<Record<string, T>>, backend: string, value: T | null): Record<string, T> {
  const wanted = backend.toLowerCase()
  const kept: Record<string, T> = {}
  for (const [key, each] of Object.entries(map)) if (key.toLowerCase() !== wanted) kept[key] = each
  if (value !== null) kept[backend] = value
  return kept
}
