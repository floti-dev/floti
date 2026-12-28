/**
 * Floti's extension for setting up llama.cpp in Pi, given with `-e` to a Pi
 * started for nothing else.
 *
 * llama.cpp is a provider of an extension Pi has built in, which `pi auth`
 * does not load, so only Pi itself can set it up, by `/login llama.cpp`. In
 * Pi's TUI this enters that command, and closes Pi once llama.cpp is set up.
 * In print mode it writes whether it is set up to stderr, as a line of JSON.
 *
 * The address and the key are typed into Pi and stay there. It imports nothing
 * from Pi, and holds only TypeScript that erases to JavaScript.
 */

const PROVIDER = 'llama.cpp'
const COMMAND = `/login ${PROVIDER}`

/** How long Pi may take to list the server's models before it closes. */
const MODELS_WITHIN_MS = 15_000

// What is used of Pi's extension API (its `core/extensions/types.d.ts`).

/** An editor in place of Pi's, which Pi gives what its own does on Enter. */
interface Editor {
  render(width: number): string[]
  invalidate(): void
  handleInput(data: string): void
  getText(): string
  setText(text: string): void
  onSubmit?: (text: string) => unknown
}

interface PiContext {
  hasUI: boolean
  modelRegistry: {
    getProviderAuthStatus(provider: string): { configured: boolean }
    refresh(options: { providers: string[]; signal: AbortSignal }): Promise<unknown>
  }
  shutdown(): void
  ui: {
    setEditorComponent(factory: (() => Editor) | undefined): void
    setEditorText(text: string): void
  }
}

export interface PiApi {
  on(event: 'session_start', handler: (event: { reason?: string }, ctx: PiContext) => void): void
}

export default function llamaCpp(pi: PiApi): void {
  pi.on('session_start', (event, ctx) => {
    if (event.reason !== 'startup') return
    const isSetUp = (): boolean => ctx.modelRegistry.getProviderAuthStatus(PROVIDER).configured
    if (!ctx.hasUI) {
      process.stderr.write(`${JSON.stringify({ provider: PROVIDER, configured: isSetUp() })}\n`)
      return
    }
    const submit = whatEnterDoes(ctx.ui)
    if (submit === undefined) {
      // A Pi that does not say leaves Enter to the person.
      ctx.ui.setEditorText(COMMAND)
      return
    }
    const before = isSetUp()
    const setUp = async (): Promise<void> => {
      await submit(COMMAND)
      // Pi shows why it was not, and stays for another try.
      if (before || !isSetUp()) return
      // Pi lists a server's models only once it has asked the server.
      const signal = AbortSignal.timeout(MODELS_WITHIN_MS)
      await ctx.modelRegistry.refresh({ providers: [PROVIDER], signal }).catch(() => undefined)
      ctx.shutdown()
    }
    // Pi's start goes on once this handler has ended.
    setTimeout(() => void setUp().catch(() => ctx.ui.setEditorText(COMMAND)), 0)
  })
}

/** What Pi does with a line entered in its editor. */
function whatEnterDoes(ui: PiContext['ui']): Editor['onSubmit'] {
  const editor: Editor = {
    render: () => [],
    invalidate: () => undefined,
    handleInput: () => undefined,
    getText: () => '',
    setText: () => undefined
  }
  ui.setEditorComponent(() => editor)
  ui.setEditorComponent(undefined)
  return editor.onSubmit
}
