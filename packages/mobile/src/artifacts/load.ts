/** One time a version's page is loaded: whether all it is made of came, and when to load it again. */
import { fileOf, refusal, type Served } from '../plugins/serve'
import { Cell } from '../runtime/store'
import type { HostRuntime, HostState } from '../runtime/types'
import type { ArtifactPages, KeptVersion } from './files'

export class PageLoad {
  /**
   * Where the host stood when the first file that did not come was asked for,
   * or null while none is missing. A page with one missing is not shown whole.
   */
  readonly missing = new Cell<HostState | null>(null)
  #files: KeptVersion['files'] = {}

  constructor(
    private readonly host: Pick<HostRuntime, 'state'>,
    private readonly pages: Pick<ArtifactPages, 'open' | 'read'>,
    private readonly artifact: string,
    private readonly version: number
  ) {}

  async open(): Promise<KeptVersion> {
    const at = this.host.state.get()
    try {
      const opened = await this.pages.open(this.artifact, this.version)
      this.#files = opened.files
      return opened
    } catch (error) {
      this.#miss(at)
      throw error
    }
  }

  async read(asked: string): Promise<Served> {
    const at = this.host.state.get()
    const served = await this.pages
      .read(this.artifact, this.version, asked)
      .catch(() => refusal(500, 'Floti could not read this file'))
    const path = fileOf(asked)
    // One the version does not list is the page's own mistake, and no other load has it.
    if (served.status !== 200 && path !== null && Object.hasOwn(this.#files, path)) this.#miss(at)
    return served
  }

  /** Whether to load it again now: something is missing, and the host has come back since it was asked for. */
  isDue(now: HostState): boolean {
    const missing = this.missing.get()
    return missing !== null && now.state === 'online' && now !== missing
  }

  #miss(at: HostState): void {
    if (this.missing.get() === null) this.missing.set(at)
  }
}
