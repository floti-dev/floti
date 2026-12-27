import type { JSX } from 'react'
import { ArtifactIcon, BackendIcon, CommandChildIcon, DocIcon, GlobeIcon, PlugIcon, TerminalIcon } from '../icons'
import type { PanelIcon } from './types'

/** What a panel is, as its icon. Its name and the facts beside it say the same in words. */
export function PanelIconView({ icon, size = 16 }: { icon: PanelIcon; size?: number | undefined }): JSX.Element {
  const box = { width: size, height: size }
  switch (icon.kind) {
    case 'session':
      return <BackendIcon backend={icon.backend} {...box} />
    case 'command':
      return <CommandChildIcon {...box} />
    case 'terminal':
      return <TerminalIcon {...box} />
    case 'file':
      return <DocIcon {...box} />
    case 'artifact':
      return <ArtifactIcon {...box} />
    case 'page':
    case 'plugin': {
      if (icon.picture !== null) return <img src={icon.picture} alt="" draggable={false} style={box} className="object-contain" />
      return icon.kind === 'page' ? <GlobeIcon {...box} /> : <PlugIcon {...box} />
    }
  }
}
