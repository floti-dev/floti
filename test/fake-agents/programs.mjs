// The fake agents as programs: each written into a folder in the form an
// install leaves it on this OS, so whatever starts it (a test's host, a
// `pnpm dev --drive` window) starts it exactly as it would start the real one.
//
// The tests' worlds (`packages/desktop/test/world.ts`) and `pnpm dev --drive`
// (`packages/desktop/scripts/drive-agents.ts`) both write theirs here.

import { mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

/**
 * Every backend with a fake in this folder that Floti can be pointed at: the
 * program name an install gives it, the script that stands in for it, and
 * the npm package it is installed as where an install is one, with the script
 * in it that the program runs (`bin/<program>.js` where none is named). The other
 * agent is a backend only of a host built with the `testkit` feature whose
 * environment asks for it, as a `pnpm dev --drive` window's does.
 */
export const FAKE_AGENTS = Object.freeze({
  'claude-code': Object.freeze({ program: 'claude', script: 'claude-code.mjs' }),
  codex: Object.freeze({ program: 'codex', script: 'codex.mjs', npmPackage: '@openai/codex' }),
  antigravity: Object.freeze({ program: 'agy', script: 'antigravity.mjs' }),
  pi: Object.freeze({
    program: 'pi',
    script: 'pi.mjs',
    npmPackage: '@earendil-works/pi-coding-agent',
    bin: 'dist/bundle/cli.js'
  }),
  opencode: Object.freeze({ program: 'opencode', script: 'opencode.mjs', npmPackage: '@opencode/cli' }),
  'other-agent': Object.freeze({ program: 'other-agent', script: 'other-agent.mjs' })
})

const HERE = dirname(fileURLToPath(import.meta.url))

/**
 * The fake for `backend` in `bin`: a `<program>.cmd` batch shim on Windows,
 * the way npm installs one, and an executable `<program>` shell script on
 * macOS and Linux. Either runs the fake's script with `node` and hands it
 * every argument unchanged. A fake of an npm package (Codex, Pi, OpenCode) is written as
 * npm's global install leaves the package: `bin` is its prefix, holding
 * `node_modules/<package>` whose own script loads the fake, and on
 * Windows the shim is the one npm's `cmd-shim` writes, which the host runs
 * as Node on that script. Returns the program's path.
 */
export function writeFakeAgent(bin, backend, { node = process.execPath, platform = process.platform } = {}) {
  const agent = FAKE_AGENTS[backend]
  if (agent === undefined) throw new Error(`no fake agent for the ${backend} backend`)
  const script = agent.npmPackage === undefined ? join(HERE, agent.script) : writePackage(bin, agent)
  if (platform === 'win32' && agent.npmPackage !== undefined) {
    const program = join(bin, `${agent.program}.cmd`)
    const relative = ['node_modules', ...agent.npmPackage.split('/'), ...packageScript(agent)].join('\\')
    writeFileSync(program, npmShim(relative))
    return program
  }
  if (platform === 'win32') {
    const program = join(bin, `${agent.program}.cmd`)
    writeFileSync(program, ['@echo off', `"${node}" "${script}" %*`, 'exit /b %ERRORLEVEL%', ''].join('\r\n'))
    return program
  }
  const program = join(bin, agent.program)
  writeFileSync(program, ['#!/bin/sh', `exec ${shellQuote(node)} ${shellQuote(script)} "$@"`, ''].join('\n'), {
    mode: 0o755
  })
  return program
}

/** One word for `sh`, whatever it holds: single quotes, with any inside closed and reopened. */
function shellQuote(text) {
  return `'${text.replace(/'/g, `'\\''`)}'`
}

/** The path in `agent`'s npm package of the script its program runs. */
function packageScript(agent) {
  return (agent.bin ?? `bin/${agent.program}.js`).split('/')
}

/** Writes `agent`'s npm package under the prefix `bin`, and answers its bin script. */
function writePackage(bin, agent) {
  const folder = join(bin, 'node_modules', ...agent.npmPackage.split('/'))
  const script = join(folder, ...packageScript(agent))
  mkdirSync(dirname(script), { recursive: true })
  writeFileSync(join(folder, 'package.json'), JSON.stringify({ name: agent.npmPackage, type: 'module' }))
  const fake = pathToFileURL(join(HERE, agent.script)).href
  writeFileSync(script, `await import(${JSON.stringify(fake)})\n`)
  return script
}

/**
 * npm's batch shim, as today's `cmd-shim` writes it, for the script at
 * `relative` from its folder: its own `node.exe` beside it, else `node`.
 */
function npmShim(relative) {
  return [
    '@ECHO off',
    'GOTO start',
    ':find_dp0',
    'SET dp0=%~dp0',
    'EXIT /b',
    ':start',
    'SETLOCAL',
    'CALL :find_dp0',
    '',
    'IF EXIST "%dp0%\\node.exe" (',
    '  SET "_prog=%dp0%\\node.exe"',
    ') ELSE (',
    '  SET "_prog=node"',
    '  SET PATHEXT=%PATHEXT:;.JS;=;%',
    ')',
    '',
    `endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  "%dp0%\\${relative}" %*`,
    ''
  ].join('\r\n')
}
