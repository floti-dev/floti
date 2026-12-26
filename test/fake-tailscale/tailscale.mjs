// A fake `tailscale`: what the host asks of the real one to share a port,
// with no network, account or tailnet.
//
//   status --json [--peers=false]       how this computer stands
//   serve status --json                 what is shared: the user's own, and
//                                       each foreground command that runs
//   serve --https=<port> <target>       shares until the process ends
//
// FAKE_TAILSCALE_DIR names its folder:
//
//   state.json   { backendState, certDomains, serve, refuses }, each optional:
//                `serve` is the user's own configuration, and `refuses` has a
//                share print that text and end (`code`) or, with no code, go
//                on having shared nothing
//   runs.jsonl   every run's arguments, a line each
//   <pid>.fg     a foreground command and what it shares
//
// A share is its process's, as the real one's is: one whose process was ended
// hard is listed no more. A command left alone ends once its folder is gone.

import { appendFileSync, existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const NAME = 'computer.example.ts.net'
const dir = process.env.FAKE_TAILSCALE_DIR
if (dir === undefined) throw new Error('FAKE_TAILSCALE_DIR is not set')
const args = process.argv.slice(2)
appendFileSync(join(dir, 'runs.jsonl'), `${JSON.stringify(args)}\n`)

const stateFile = join(dir, 'state.json')
const state = existsSync(stateFile) ? JSON.parse(readFileSync(stateFile, 'utf8')) : {}
const print = (value) => process.stdout.write(`${typeof value === 'string' ? value : JSON.stringify(value)}\n`)

function alive(pid) {
  try {
    process.kill(pid, 0)
    return true
  } catch {
    return false
  }
}

const served = (port, target) => ({
  TCP: { [port]: { HTTPS: true } },
  Web: { [`${NAME}:${port}`]: { Handlers: { '/': { Proxy: target } } } }
})

if (args[0] === 'status') {
  print({
    BackendState: state.backendState ?? 'Running',
    CertDomains: state.certDomains === undefined ? [NAME] : state.certDomains
  })
} else if (args[0] === 'serve' && args[1] === 'status') {
  const foreground = {}
  for (const file of readdirSync(dir)) {
    const pid = /^(\d+)\.fg$/.exec(file)?.[1]
    if (pid !== undefined && alive(Number(pid))) {
      const { port, target } = JSON.parse(readFileSync(join(dir, file), 'utf8'))
      foreground[pid] = served(port, target)
    }
  }
  print({ ...(state.serve ?? {}), ...(Object.keys(foreground).length === 0 ? {} : { Foreground: foreground }) })
} else if (args[0] === 'serve' && args.length === 3 && args[1].startsWith('--https=')) {
  const port = Number(args[1].slice('--https='.length))
  if (state.refuses !== undefined) {
    process.stderr.write(`${state.refuses.says}\n`)
    if (state.refuses.code !== undefined) process.exit(state.refuses.code)
  } else {
    writeFileSync(join(dir, `${process.pid}.fg`), JSON.stringify({ port, target: args[2] }))
    print(`Available within your tailnet:\n\nhttps://${NAME}:${port}/\n|-- proxy ${args[2]}\n\nPress Ctrl+C to exit.`)
  }
  setInterval(() => {
    if (!existsSync(dir)) process.exit(0)
  }, 1000)
} else {
  // Anything else is a command the host must never run.
  process.stderr.write(`the fake tailscale takes no: ${args.join(' ')}\n`)
  process.exit(2)
}
