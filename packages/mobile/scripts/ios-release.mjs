/**
 * Makes the Xcode project that the app is archived and uploaded from, from a
 * fresh clone on, and opens it. `IPHONE.md` has what comes before and after.
 *
 *   node scripts/ios-release.mjs [--team <id>] [--jobs <n>] [--no-open]
 *
 * `--team` is the Apple team that signs the app. It is kept in `.apple-team`,
 * which git ignores, and need not be given again. `--jobs` holds cargo to that
 * many jobs, for a Mac short of memory.
 *
 * The project is made anew each time, with a build number of its own: what is
 * changed in it by hand is gone.
 */
import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { app, checkTools, makeProject, optionsOf, step } from './ios-steps.mjs'
import { buildNumberAt, teamIdOf } from './release.mjs'

const TEAM = join(app, '.apple-team')

const options = optionsOf(
  { team: { type: 'string' }, jobs: { type: 'string' }, 'no-open': { type: 'boolean' } },
  'node scripts/ios-release.mjs [--team <id>] [--jobs <n>] [--no-open]',
  ({ team }) => {
    if (team !== undefined && !teamIdOf(team)) throw new Error('--team takes the ten letters and digits of a team’s id')
  }
)
checkTools()
if (options.team) writeFileSync(TEAM, `${teamIdOf(options.team)}\n`)
const team = existsSync(TEAM) ? teamIdOf(readFileSync(TEAM, 'utf8')) : null

// Expo and the plugins leave alone what a project already has.
rmSync(join(app, 'ios'), { recursive: true, force: true })
const build = buildNumberAt(new Date())
makeProject({ jobs: options.jobs, settings: { FLOTI_BUILD_NUMBER: build, FLOTI_APPLE_TEAM: team ?? '' } })

const { version } = JSON.parse(readFileSync(join(app, 'app.json'), 'utf8')).expo
console.warn(`\nReady: Floti ${version}, build ${build}, ${team ? `team ${team}` : 'no team'}`)
if (!team) console.warn('Without a team Xcode cannot sign it: run this again with --team <id>.')
if (!options['no-open']) step('Xcode', 'open', 'ios/Floti.xcworkspace')
