import { describe, expect, it } from 'vitest'
import {
  agentServerName,
  agentToolName,
  MANIFEST_LIMITS,
  normalizeEntry,
  originMatches,
  parseOrigin,
  placeholders,
  SUPPORTED_API_VERSIONS,
  validateManifest,
  type ManifestResult,
  type NormalizedManifest
} from '../src/manifest.js'
import { MINIMAL, SAMPLE, TEMPLATE } from './fixtures'

/**
 * The validator Floti runs on every plugin it loads and `floti-plugin validate`
 * runs on every plugin somebody builds. What it accepts is what Floti will
 * load; what it says when it refuses is what the author reads.
 */


function accepted(result: ManifestResult): NormalizedManifest {
  if (!result.ok) throw new Error(`refused: ${result.errors.join('; ')}`)
  return result.manifest
}

/** The errors for `MINIMAL` with `patch` over it. */
function errorsFor(patch: Record<string, unknown>): string[] {
  const result = validateManifest({ ...MINIMAL, ...patch })
  return result.ok ? [] : result.errors
}

describe('validateManifest - plugins that ship', () => {
  it('accepts the sample plugin, the fixture every test drives, with nothing to warn about', () => {
    const result = validateManifest(SAMPLE)
    expect(result.warnings).toEqual([])
    const manifest = accepted(result)
    expect(manifest.id).toBe('sample')
    expect(manifest.service).toEqual({ kind: 'node', command: 'service/main.mjs', args: [], env: {}, start: 'demand' })
    expect(manifest.exec['echo']).toEqual({ command: 'node', args: ['programs/echo.mjs'], env: { SAMPLE_TOKEN: '{{sample-token}}' } })
    expect(manifest.network.map((pattern) => pattern.origin)).toEqual(['http://127.0.0.1:4790'])
  })

  it('accepts the template `floti-plugin create` writes, with nothing to warn about', () => {
    const result = validateManifest(TEMPLATE)
    expect(result.warnings).toEqual([])
    const manifest = accepted(result)
    expect(manifest.apiVersion).toBe(2)
    expect(manifest.background).toBe('background/main.js')
    expect(manifest.commands).toEqual([{ id: 'open', title: 'Open a page', tab: 'page' }])
  })
})

describe('validateManifest - what a manifest leaves out', () => {
  it('fills every optional part in, so nothing downstream asks whether it is there', () => {
    expect(accepted(validateManifest(MINIMAL))).toEqual({
      apiVersion: 2,
      id: 'minimal',
      name: 'Minimal',
      version: null,
      description: null,
      icon: null,
      rail: null,
      panels: {},
      tabs: {},
      pageStrip: false,
      background: null,
      commands: [],
      settings: [],
      network: [],
      secrets: [],
      exec: {},
      service: null,
      agent: null,
      sessions: { start: false, list: false }
    })
  })

  it('writes every path one way and every origin canonically', () => {
    const manifest = accepted(
      validateManifest({
        ...MINIMAL,
        name: '  Spaced  ',
        icon: './art\\icon.SVG',
        tabs: { run: { title: 'Run', entry: 'dist//tabs/./run.html' } },
        network: ['HTTPS://API.Example.com:443/', 'http://127.0.0.1:8080', 'https://api.example.com'],
        exec: { git: 'git' },
        service: { command: 'srv', start: 'enable' }
      })
    )
    expect(manifest.name).toBe('Spaced')
    expect(manifest.icon).toBe('art/icon.SVG')
    expect(manifest.tabs['run']?.entry).toBe('dist/tabs/run.html')
    // The duplicate spelled differently is one origin.
    expect(manifest.network.map((pattern) => pattern.origin)).toEqual(['https://api.example.com', 'http://127.0.0.1:8080'])
    expect(manifest.exec['git']).toEqual({ command: 'git', args: [], env: {} })
    expect(manifest.service).toEqual({ kind: 'command', command: 'srv', args: [], env: {}, start: 'enable' })
  })

  it('gathers the tabs into one page strip only when asked, and says when there are no tabs to gather', () => {
    const tabs = { run: { title: 'Run', entry: 'run.html' } }
    const strip = validateManifest({ ...MINIMAL, tabs, pageStrip: true })
    expect(accepted(strip).pageStrip).toBe(true)
    expect(strip.warnings).toEqual([])
    expect(accepted(validateManifest({ ...MINIMAL, tabs, pageStrip: false })).pageStrip).toBe(false)

    expect(validateManifest({ ...MINIMAL, pageStrip: true }).warnings).toEqual([
      'pageStrip has no tabs to hold: it gathers the tabs the manifest declares, and this one declares none'
    ])
    expect(errorsFor({ ...MINIMAL, tabs, pageStrip: 'yes' })).toEqual(['pageStrip must be true or false'])
  })

  it('says which panels and tabs work on a phone: the ones that say so', () => {
    const page = { title: 'Page', entry: 'page.html' }
    const pages = { said: { ...page, mobile: true }, denied: { ...page, mobile: false }, silent: page }
    const manifest = accepted(validateManifest({ ...MINIMAL, panels: pages, tabs: pages }))
    const said = { said: true, denied: false, silent: false }
    for (const surface of [manifest.panels, manifest.tabs]) {
      expect(Object.fromEntries(Object.entries(surface).map(([key, spec]) => [key, spec.mobile]))).toEqual(said)
    }
    // A page may be called mobile.
    expect(errorsFor({ tabs: { mobile: page } })).toEqual([])
  })

  it.each([
    ['mobile', { mobile: true }],
    ['rail.mobile', { panels: { main: { title: 'M', entry: 'm.html' } }, rail: { title: 'R', panel: 'main', mobile: true } }],
    ['pageStrip.mobile', { pageStrip: { mobile: true } }],
    ['background.mobile', { background: { mobile: true } }],
    ['commands[1].mobile', { background: 'bg.mjs', commands: [{ id: 'a', title: 'A' }, { id: 'b', title: 'B', mobile: false }] }],
    ['panels.main.actions[0].mobile', { panels: { main: { title: 'M', entry: 'm.html', actions: [{ id: 'a', title: 'A', icon: 'plus', mobile: true }] } } }]
  ])('refuses %s, and says where it belongs', (where, patch) => {
    const belongs = 'mobile belongs on a panel or a tab: panels.<name>.mobile or tabs.<name>.mobile'
    expect(errorsFor(patch)).toContain(where.replace(/mobile$/, belongs))
    expect(validateManifest({ ...MINIMAL, ...patch }).warnings).toEqual(where === 'mobile' ? [] : expect.any(Array))
  })

  it('gives its pages what sessions lists and nothing more, and says when it has no page to ask from', () => {
    const panels = { main: { title: 'Main', entry: 'main.html' } }
    const both = validateManifest({ ...MINIMAL, panels, sessions: ['start', 'list'] })
    expect(accepted(both).sessions).toEqual({ start: true, list: true })
    expect(both.warnings).toEqual([])
    expect(accepted(validateManifest({ ...MINIMAL, panels, sessions: ['list'] })).sessions).toEqual({ start: false, list: true })
    expect(accepted(validateManifest({ ...MINIMAL, panels, sessions: [] })).sessions).toEqual({ start: false, list: false })

    // Seeing the list needs no page of its own: the background may read it.
    expect(validateManifest({ ...MINIMAL, sessions: ['list'] }).warnings).toEqual([])
    expect(validateManifest({ ...MINIMAL, sessions: ['start'] }).warnings).toEqual([
      'sessions "start" needs a panel or a tab: only a click in one of its pages can ask for a session, and this manifest declares neither'
    ])
    const shape = 'sessions must be a list of "start" and "list"'
    expect(errorsFor({ ...MINIMAL, panels, sessions: true })).toEqual([shape])
    expect(errorsFor({ ...MINIMAL, panels, sessions: ['start', 'stop'] })).toEqual([shape])
    expect(errorsFor({ ...MINIMAL, panels, sessions: ['list', 'list'] })).toEqual(['sessions lists the same thing twice'])
  })

  it('starts a service on demand unless it says otherwise, and takes null for none', () => {
    expect(accepted(validateManifest({ ...MINIMAL, service: { node: 'srv.mjs' } })).service?.start).toBe('demand')
    expect(accepted(validateManifest({ ...MINIMAL, service: null })).service).toBeNull()
  })
})

describe('validateManifest - apiVersion', () => {
  it('runs version 2 alone', () => {
    expect(SUPPORTED_API_VERSIONS).toEqual([2])
    expect(accepted(validateManifest(MINIMAL)).apiVersion).toBe(2)
  })

  it('refuses an apiVersion 1 manifest first and alone, naming version 2 as the only one', () => {
    const result = validateManifest({ apiVersion: 1, id: 'old', name: 'Old', background: 'bg.html' })
    expect(result).toMatchObject({ ok: false, errors: ['apiVersion 1 is not supported: this Floti runs only apiVersion 2 plugins'] })
  })

  it('says an unsupported version first and alone: a plugin for another version fails everything else for reasons not its own', () => {
    const result = validateManifest({ apiVersion: 3, id: 'NOT VALID', name: '', panels: 'nope' })
    expect(result.ok).toBe(false)
    expect(result.ok ? [] : result.errors).toEqual(['apiVersion 3 is not supported: this Floti runs only apiVersion 2 plugins'])
  })

  it('says a missing version, and a version that is not a number', () => {
    expect(validateManifest({ id: 'x', name: 'X' })).toMatchObject({
      ok: false,
      errors: ['apiVersion is missing: this Floti runs only apiVersion 2 plugins']
    })
    expect(validateManifest({ apiVersion: '2', id: 'x', name: 'X' })).toMatchObject({
      ok: false,
      errors: ['apiVersion "2" is not supported: this Floti runs only apiVersion 2 plugins']
    })
  })

  it('S2: passes a background that is a .js or .mjs module', () => {
    for (const background of ['dist/background.js', 'background.mjs']) {
      expect(accepted(validateManifest({ ...MINIMAL, background })).background).toBe(background)
    }
  })

  it('S2: refuses a background page, saying a background is a module', () => {
    expect(errorsFor({ background: 'background.html' })).toEqual(['background must be a .js or .mjs module'])
  })

  it("S2: says a version the caller does not run in the host's words, naming what it runs", () => {
    // The host's own tests assert this sentence (crates/host/src/plugins/manifest.rs).
    expect(validateManifest({ ...MINIMAL, apiVersion: 1 }, { apiVersions: [2] })).toMatchObject({
      ok: false,
      errors: ['apiVersion 1 is not supported: this host runs only apiVersion 2 plugins']
    })
    expect(validateManifest({ ...MINIMAL, apiVersion: 3 }, { apiVersions: [2] })).toMatchObject({
      ok: false,
      errors: ['apiVersion 3 is not supported: this host runs only apiVersion 2 plugins']
    })
  })

  it('refuses a version the SDK does not speak even when a caller names it', () => {
    expect(validateManifest({ ...MINIMAL, apiVersion: 1 }, { apiVersions: [1, 2] })).toMatchObject({
      ok: false,
      errors: ['apiVersion 1 is not supported: this host runs only apiVersion 2 plugins']
    })
  })

  it('refuses anything that is not an object', () => {
    for (const value of [null, [], 'text', 1]) {
      expect(validateManifest(value)).toMatchObject({ ok: false, errors: ['floti-plugin.json must be a JSON object'] })
    }
  })
})

describe('validateManifest - unknown fields', () => {
  it('warns about a field it does not know and still loads the plugin', () => {
    const result = validateManifest({ ...MINIMAL, $schema: './schema.json', tab: {}, colour: 'red' })
    expect(result.ok).toBe(true)
    expect(result.warnings).toEqual([
      '"tab" is not a manifest field and is ignored',
      '"colour" is not a manifest field and is ignored'
    ])
  })
})

describe('validateManifest - every problem, in one pass', () => {
  it('reports all of them rather than the first', () => {
    const errors = errorsFor({ id: 'Bad Id', name: '', icon: 'icon.gif', network: ['ftp://x.example'] })
    expect(errors).toHaveLength(4)
  })

  it.each([
    ['an id that is not lower-case letters, digits and dashes', { id: 'My_Plugin' }, 'id must be 1-63'],
    ['an id too long', { id: 'a'.repeat(64) }, 'id must be 1-63'],
    ['no name', { name: undefined }, 'name must be a non-empty string'],
    ['a blank name', { name: '   ' }, 'name must be a non-empty string'],
    ['a name too long', { name: 'x'.repeat(61) }, 'name must be at most 60 characters'],
    ['an icon that is not svg or png', { icon: 'icon.gif' }, 'icon must be a .svg or .png file'],
    ['a page outside the folder', { tabs: { a: { title: 'A', entry: '../a.html' } } }, 'must be a relative path that stays inside'],
    ['a page by absolute path', { tabs: { a: { title: 'A', entry: 'C:\\a.html' } } }, 'must be a relative path that stays inside'],
    ['a page under Floti runtime prefix', { tabs: { a: { title: 'A', entry: './__floti/a.html' } } }, 'may not be under __floti/'],
    ['a page that is not html', { tabs: { a: { title: 'A', entry: 'a.js' } } }, 'must be a .html file'],
    ['mobile that is not true or false', { tabs: { a: { title: 'A', entry: 'a.html', mobile: 1 } } }, 'tabs.a.mobile must be true or false'],
    ['a surface key that is not a name', { panels: { Main: { title: 'M', entry: 'm.html' } } }, 'panels key "Main"'],
    [
      'an action icon Floti does not have',
      { panels: { main: { title: 'M', entry: 'm.html', actions: [{ id: 'go', title: 'Go', icon: 'rocket' }] } } },
      'icon must be one of refresh'
    ],
    [
      'too many actions',
      {
        panels: {
          main: {
            title: 'M',
            entry: 'm.html',
            actions: Array.from({ length: MANIFEST_LIMITS.actions + 1 }, (_, n) => ({ id: `a${String(n)}`, title: 'A', icon: 'plus' }))
          }
        }
      },
      'actions may hold at most 5'
    ],
    ['a rail naming no panel', { rail: { title: 'R', panel: 'missing' } }, 'rail.panel must name one of the panels - "missing" is not one'],
    [
      'a command naming no tab',
      { background: 'bg.mjs', commands: [{ id: 'go', title: 'Go', tab: 'missing' }] },
      'commands[0].tab must name one of the tabs'
    ],
    ['a command nothing can receive', { commands: [{ id: 'go', title: 'Go' }] }, 'needs a background or a rail panel'],
    [
      'a command id used twice',
      { background: 'bg.mjs', commands: [{ id: 'go', title: 'Go' }, { id: 'go', title: 'Again' }] },
      'commands[1].id "go" is used twice'
    ],
    ['a setting type Floti does not draw', { settings: [{ key: 'a', label: 'A', type: 'colour' }] }, 'type must be one of text'],
    ['a setting key used twice', { settings: [{ key: 'a', label: 'A', type: 'toggle' }, { key: 'a', label: 'B', type: 'toggle' }] }, 'is used twice'],
    ['a select with no options', { settings: [{ key: 'a', label: 'A', type: 'select', options: [] }] }, 'options must be a non-empty array'],
    [
      'a select default that is not an option',
      { settings: [{ key: 'a', label: 'A', type: 'select', options: [{ value: 'x', label: 'X' }], default: 'y' }] },
      "default must be one of the options' values"
    ],
    ['a number default outside its bounds', { settings: [{ key: 'a', label: 'A', type: 'number', min: 1, max: 5, default: 9 }] }, 'default is outside min and max'],
    ['a number whose min is above its max', { settings: [{ key: 'a', label: 'A', type: 'number', min: 5, max: 1 }] }, 'min is above'],
    ['a toggle default that is not a boolean', { settings: [{ key: 'a', label: 'A', type: 'toggle', default: 'yes' }] }, 'default must be true or false'],
    ['a secret setting for an undeclared key', { settings: [{ key: 'a', label: 'A', type: 'secret', secret: 'token' }] }, 'secret must name a key from secrets'],
    ['a secret key with spaces', { secrets: ['my token'] }, 'secrets[0] must be letters'],
    ['a secret key listed twice', { secrets: ['token', 'token'] }, 'secrets lists "token" twice'],
    ['an origin with a path', { network: ['https://api.example.com/v1'] }, 'network[0] must be an origin'],
    ['an origin on another scheme', { network: ['ftp://files.example.com'] }, 'network[0] must be an origin'],
    ['a wildcard over an address', { network: ['https://*.127.0.0.1'] }, 'network[0] must be an origin'],
    ['a wildcard over a bare host', { network: ['https://*.localhost'] }, 'network[0] must be an origin'],
    ['a port out of range', { network: ['http://127.0.0.1:70000'] }, 'network[0] must be an origin'],
    ['a program with leading space', { exec: { git: ' git' } }, 'exec.git must be a program name or path'],
    ['program arguments that are not strings', { exec: { git: { command: 'git', args: ['log', 3] } } }, 'exec.git.args must be an array of strings'],
    ['an environment name that is not one', { exec: { git: { command: 'git', env: { 'BAD-NAME': 'x' } } } }, 'is not an environment variable name'],
    ['an undeclared secret in an environment', { exec: { git: { command: 'git', env: { TOKEN: '{{token}}' } } } }, 'exec.git.env.TOKEN uses {{token}}, which secrets does not declare'],
    ['a service with both command and node', { service: { command: 'srv', node: 'srv.mjs' } }, 'service must have exactly one of command and node'],
    ['a service with neither', { service: {} }, 'service must have exactly one of command and node'],
    ['a node service that is not a script', { service: { node: 'srv.py' } }, 'service.node must be a .js or .mjs or .cjs file'],
    ['a service start Floti does not know', { service: { node: 'srv.mjs', start: 'boot' } }, 'service.start must be "enable" or "demand"']
  ])('refuses %s', (_what, patch, message) => {
    const errors = errorsFor(patch)
    expect(errors.length).toBeGreaterThan(0)
    expect(errors.join('\n')).toContain(message)
  })
})

describe('validateManifest - tools for sessions', () => {
  const tool = { description: 'Lists the things.' }

  it('reads the tools in the order the manifest lists them, with an empty object schema where it wrote none', () => {
    const schema = { type: 'object', properties: { title: { type: 'string' } }, required: ['title'] }
    const manifest = accepted(
      validateManifest({
        ...MINIMAL,
        background: 'bg.mjs',
        agent: {
          instructions: '  Use these for the list.  ',
          tools: { list_things: tool, 'add-thing': { description: 'Adds one.', inputSchema: schema } }
        }
      })
    )
    expect(manifest.agent).toEqual({
      instructions: 'Use these for the list.',
      tools: [
        { name: 'list_things', description: 'Lists the things.', inputSchema: { type: 'object', properties: {} }, readOnly: false },
        { name: 'add-thing', description: 'Adds one.', inputSchema: schema, readOnly: false }
      ]
    })
  })

  it('reads a tool marked read-only as one, and any other as not', () => {
    const manifest = accepted(
      validateManifest({
        ...MINIMAL,
        background: 'bg.mjs',
        agent: {
          tools: {
            list_things: { ...tool, readOnly: true },
            add_thing: { description: 'Adds one.', readOnly: false },
            drop_thing: { description: 'Drops one.' }
          }
        }
      })
    )
    expect(manifest.agent?.tools.map(({ name, readOnly }) => ({ name, readOnly }))).toEqual([
      { name: 'list_things', readOnly: true },
      { name: 'add_thing', readOnly: false },
      { name: 'drop_thing', readOnly: false }
    ])
  })

  it('names the server and every tool the way a session sees them', () => {
    expect(agentServerName('sample')).toBe('floti-plugin-sample')
    expect(agentToolName('sample', 'list_items')).toBe('mcp__floti-plugin-sample__list_items')
  })

  it('takes no instructions as none', () => {
    const manifest = accepted(validateManifest({ ...MINIMAL, background: 'bg.mjs', agent: { tools: { go: tool } } }))
    expect(manifest.agent?.instructions).toBeNull()
  })

  it.each([
    ['an agent that is not an object', { background: 'bg.mjs', agent: [] }, 'agent must be an object'],
    ['no tools', { background: 'bg.mjs', agent: { instructions: 'x' } }, 'agent.tools must be an object with at least one tool'],
    ['an empty tools object', { background: 'bg.mjs', agent: { tools: {} } }, 'agent.tools must be an object with at least one tool'],
    ['tools with no background to answer them', { agent: { tools: { go: tool } } }, 'needs a background'],
    ['a tool name with capitals', { background: 'bg.mjs', agent: { tools: { ListThings: tool } } }, 'agent.tools key "ListThings"'],
    ['a tool name starting with a digit', { background: 'bg.mjs', agent: { tools: { '1go': tool } } }, 'agent.tools key "1go"'],
    ['a tool with no description', { background: 'bg.mjs', agent: { tools: { go: {} } } }, 'agent.tools.go.description must be a non-empty string'],
    ['a tool that is not an object', { background: 'bg.mjs', agent: { tools: { go: 'Lists.' } } }, 'agent.tools.go must be an object'],
    [
      'a tool read-only in words rather than true or false',
      { background: 'bg.mjs', agent: { tools: { go: { ...tool, readOnly: 'yes' } } } },
      'agent.tools.go.readOnly must be true or false'
    ],
    [
      'a description too long',
      { background: 'bg.mjs', agent: { tools: { go: { description: 'd'.repeat(2001) } } } },
      'agent.tools.go.description must be at most 2000 characters'
    ],
    ['instructions too long', { background: 'bg.mjs', agent: { instructions: 'i'.repeat(2001), tools: { go: tool } } }, 'at most 2000'],
    [
      'an input schema that is not an object schema',
      { background: 'bg.mjs', agent: { tools: { go: { ...tool, inputSchema: { type: 'string' } } } } },
      'agent.tools.go.inputSchema must be a JSON Schema whose type is "object"'
    ],
    [
      'an input schema too large',
      { background: 'bg.mjs', agent: { tools: { go: { ...tool, inputSchema: { type: 'object', description: 'x'.repeat(17_000) } } } } },
      'agent.tools.go.inputSchema must be at most 16 KB'
    ],
    [
      'more tools than a session should be handed',
      {
        background: 'bg.mjs',
        agent: { tools: Object.fromEntries(Array.from({ length: MANIFEST_LIMITS.tools + 1 }, (_, n) => [`t${String(n)}`, tool])) }
      },
      'agent.tools may hold at most 50'
    ],
    [
      'a name a session would be handed past 64 characters',
      { id: 'a-plugin-with-a-rather-long-id', background: 'bg.mjs', agent: { tools: { list_every_single_thing: tool } } },
      'a session sees it as mcp__floti-plugin-a-plugin-with-a-rather-long-id__list_every_single_thing, which is 73 characters; Claude takes at most 64'
    ]
  ])('refuses %s', (_what, patch, message) => {
    const errors = errorsFor(patch)
    expect(errors.length).toBeGreaterThan(0)
    expect(errors.join('\n')).toContain(message)
  })
})

describe("the name a session sees for a plugin's tool", () => {
  const tool = { description: 'Lists the things.' }
  // mcp__ (5) + floti-plugin- (13) + the id + __ (2) + the tool: 20 characters and the two names.
  const id = 'abcdefghijklmnopqrst'

  it('is accepted at 64 characters, the most Claude takes', () => {
    const name = `list_${'x'.repeat(64 - 20 - id.length - 5)}`
    expect(`mcp__floti-plugin-${id}__${name}`).toHaveLength(64)
    expect(errorsFor({ id, background: 'bg.mjs', agent: { tools: { [name]: tool } } })).toEqual([])
  })

  it('is refused one character past it, naming the limit', () => {
    const name = `list_${'x'.repeat(64 - 20 - id.length - 4)}`
    expect(errorsFor({ id, background: 'bg.mjs', agent: { tools: { [name]: tool } } }).join('\n')).toContain(
      `which is 65 characters; Claude takes at most 64. Shorten the tool's name or the plugin's id`
    )
  })
})

describe('the helpers Floti uses on what the validator accepted', () => {
  it('finds every placeholder, repeats kept', () => {
    expect(placeholders('Bearer {{token}} and {{token}} {{a.b-c_d}} {{ not }} {{}}')).toEqual(['token', 'token', 'a.b-c_d'])
  })

  it('reads an origin, and matches a wildcard against subdomains only', () => {
    const wildcard = parseOrigin('https://*.example.com')
    expect(wildcard).toMatchObject({ host: 'example.com', wildcard: true, port: 443, origin: 'https://*.example.com' })
    if (wildcard === null) throw new Error('unreachable')
    expect(originMatches(wildcard, new URL('https://api.example.com/x'))).toBe(true)
    expect(originMatches(wildcard, new URL('https://example.com/x'))).toBe(false)
    expect(originMatches(wildcard, new URL('http://api.example.com/x'))).toBe(false)
    expect(originMatches(wildcard, new URL('https://api.example.com:8443/x'))).toBe(false)
    const local = parseOrigin(' http://127.0.0.1:4790/ ')
    expect(local?.origin).toBe('http://127.0.0.1:4790')
  })

  it('writes a path in one spelling, or refuses it', () => {
    expect(normalizeEntry('./dist\\a//b.html')).toBe('dist/a/b.html')
    expect(normalizeEntry('a/../b.html')).toBeNull()
    expect(normalizeEntry('/abs.html')).toBeNull()
    expect(normalizeEntry('C:x.html')).toBeNull()
    expect(normalizeEntry(' a.html')).toBeNull()
    expect(normalizeEntry('./')).toBeNull()
  })
})
