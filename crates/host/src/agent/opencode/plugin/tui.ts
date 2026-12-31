/**
 * The part of Floti's plugin that runs in OpenCode's screen, which alone knows
 * the session on it. It keeps that in the launch folder, where the other part
 * (`index.ts`) reads it. OpenCode gives it no options, so the folder comes from
 * the environment.
 */
import { renameSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

/** Read by the other part, under the same name there. */
const SCREEN_FILE = 'screen.json'

/** How often the screen is looked at, as OpenCode tells of no change. */
const LOOK_EVERY_MS = 250

export interface Screen {
  ui: { router: { current(): { type: string; sessionID?: string } } }
}

export default {
  id: 'floti.screen',

  setup(screen: Screen): () => void {
    const folder = process.env.FLOTI_LAUNCH_DIR
    if (!folder) return () => undefined
    const file = join(folder, SCREEN_FILE)
    let kept: string | undefined
    const look = (): void => {
      const { sessionID } = screen.ui.router.current()
      // The page a new session starts from is none yet.
      if (sessionID === undefined || sessionID === kept) return
      try {
        writeFileSync(`${file}.tmp`, JSON.stringify({ sessionID }))
        renameSync(`${file}.tmp`, file)
        kept = sessionID
      } catch {
        // The next look writes it.
      }
    }
    look()
    const timer = setInterval(look, LOOK_EVERY_MS)
    return () => clearInterval(timer)
  }
}
