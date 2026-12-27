import { isAbsolute, resolve, sep } from 'node:path'

/**
 * The Files view's one hand-off on this computer: a file opened in VS Code.
 * Everything else the view does - its tree, its reads, its watch - is the
 * local host's (`host/files.ts`).
 */

export interface FilesService {
  /** VS Code's name on this machine, or null where nothing handles `vscode://`. */
  editor(): string | null
  openInEditor(path: string, line: number | null): Promise<{ opened: boolean }>
}

export interface FilesServiceDeps {
  /** `app.getApplicationNameForProtocol`: `''` where nothing handles the scheme. */
  protocolHandler: (url: string) => string
  /** `shell.openExternal`. */
  openExternal: (url: string) => Promise<void>
}

/**
 * A `vscode://file/...` URL for a path, at a line where there is one.
 *
 * Each segment is encoded on its own, so a `#` or a space in a folder name is
 * part of the path rather than the start of a fragment - and the drive's colon
 * is left alone, because VS Code reads `C%3A` as a folder named that.
 */
export function vscodeUrl(path: string, line: number | null): string {
  const segments = resolve(path).split(sep).join('/').replace(/^\/+/, '').split('/')
  const encoded = segments
    .map((segment, index) => (index === 0 && /^[A-Za-z]:$/.test(segment) ? segment : encodeURIComponent(segment)))
    .join('/')
  const at = line !== null && Number.isInteger(line) && line > 0 ? `:${String(line)}:1` : ''
  return `vscode://file/${encoded}${at}`
}

export function createFilesService(deps: FilesServiceDeps): FilesService {
  return {
    editor: () => {
      const name = deps.protocolHandler('vscode://')
      return name === '' ? null : name
    },

    openInEditor: async (path, line) => {
      if (!isAbsolute(path)) return { opened: false }
      if (deps.protocolHandler('vscode://') === '') return { opened: false }
      try {
        await deps.openExternal(vscodeUrl(path, line))
        return { opened: true }
      } catch {
        return { opened: false }
      }
    }
  }
}
