import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { beforeEach, describe, expect, it } from 'vitest'
import { createFilesService, vscodeUrl, type FilesService } from './files'

/**
 * The Files view's hand-off to VS Code, through VS Code's own URL handler and nothing else.
 */

const FILE = join(tmpdir(), 'a folder', 'a.ts')

let service: FilesService
let opened: string[]
let handler: string

beforeEach(() => {
  opened = []
  handler = 'Visual Studio Code'
  service = createFilesService({
    protocolHandler: () => handler,
    openExternal: async (url) => {
      opened.push(url)
    }
  })
})

describe('the editor hand-off', () => {
  it('opens a file in VS Code at a line through its URL handler, wherever it is', async () => {
    expect(service.editor()).toBe('Visual Studio Code')
    expect(await service.openInEditor(FILE, 2)).toEqual({ opened: true })
    expect(opened).toEqual([vscodeUrl(FILE, 2)])

    expect(await service.openInEditor('a.ts', null)).toEqual({ opened: false })
    handler = ''
    expect(service.editor()).toBeNull()
    expect(await service.openInEditor(FILE, null)).toEqual({ opened: false })
    expect(opened).toHaveLength(1)
  })
})

describe('vscodeUrl', () => {
  it('encodes each folder on its own and leaves the drive alone', () => {
    if (process.platform !== 'win32') return
    expect(vscodeUrl('C:\\work\\my repo\\#1\\a.ts', 12)).toBe('vscode://file/C:/work/my%20repo/%231/a.ts:12:1')
    expect(vscodeUrl('C:\\work', null)).toBe('vscode://file/C:/work')
  })
})
