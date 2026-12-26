import { openPort, PortError, PortError_Tags } from '../../modules/mobile-core/src'
import { localPage } from '../../modules/local-page/src'
import { NotOpened, type OpenPort, Pages } from '../pages/pages'
import type { HostsRuntime } from '../runtime/types'
import { argbOf } from '../session/terminal/look'

/** The pages of the hosts' sessions, shown in the phone's browser. Called once. */
export function startPages(hosts: HostsRuntime): Pages {
  const pages = new Pages(hosts, {
    open,
    show: (address, ground) => localPage.show(address, argbOf(ground))
  })
  localPage.addListener('left', () => pages.close())
  return pages
}

async function open(host: string, sessions: readonly number[], port: number): Promise<OpenPort> {
  try {
    const opened = await openPort(host, sessions.map(BigInt), port)
    return { session: Number(opened.session()), local: opened.local(), close: () => opened.close() }
  } catch (error) {
    if (!PortError.instanceOf(error)) throw error
    switch (error.tag) {
      case PortError_Tags.NotListening:
        throw new NotOpened('notListening')
      case PortError_Tags.Offline:
        throw new NotOpened('offline')
      case PortError_Tags.NoFreePort:
        throw new NotOpened('noFreePort')
    }
  }
}
