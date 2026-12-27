import { useCallback } from 'react'
import type { ConversationResume, ResumePlace } from '../useConversationResume'
import type { EndedInGroup } from './listed'
import type { Groups } from './useGroups'

export interface GroupResumeDeps extends Pick<ResumePlace, 'grid' | 'adopt' | 'warn'> {
  resume: Pick<ConversationResume, 'exclusive' | 'resumeOn'>
  groups: Pick<Groups, 'show' | 'inside'>
  onProblem: (message: string) => void
}

/** Resumes a session of a group that ended, by the id of its panel. The group is shown, and the session takes its place in it as its host lists it. */
export function useGroupResume({ resume, groups, grid, adopt, warn, onProblem }: GroupResumeDeps): (host: string, group: string, panel: number) => void {
  const { exclusive, resumeOn } = resume
  return useCallback(
    (host, group, panel) => {
      const ended = groups.inside(host, group).ended.find((each: EndedInGroup) => each.panel === panel)
      if (ended === undefined) return
      groups.show(host, group)
      void exclusive(`group:${host}:${String(ended.id)}`, () => resumeOn(host, ended.conversation, undefined, { ended: ended.id, grid, adopt, warn }))?.then(
        (problem) => {
          if (problem !== null) onProblem(problem)
        }
      )
    },
    [exclusive, resumeOn, groups, grid, adopt, warn, onProblem]
  )
}
