import { readdirSync, readFileSync } from 'node:fs'
import { dirname, join, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'
import { expect, it } from 'vitest'

const src = dirname(fileURLToPath(import.meta.url))
const app = dirname(src)

it('takes nothing from a folder that the bundler does not read', () => {
  const config = readFileSync(join(app, 'metro.config.mjs'), 'utf8')
  const read = [app, ...[...config.matchAll(/resolve\(app, '([^']+)'\)/g)].map(([, folder]) => resolve(app, folder ?? ''))]
  const unread = readdirSync(src, { recursive: true, encoding: 'utf8' })
    .filter((file) => /\.tsx?$/.test(file) && !/\.test\.tsx?$/.test(file))
    .flatMap((file) =>
      [...readFileSync(join(src, file), 'utf8').matchAll(/^(?:import|export|\}) (?!type\b).*?from '(\.[^']+)'/gm)]
        .map(([, target]) => resolve(src, dirname(file), target ?? ''))
        .filter((target) => !read.some((folder) => target.startsWith(folder + sep)))
        .map((target) => `${file}: ${target}`)
    )
  expect(unread).toEqual([])
})
