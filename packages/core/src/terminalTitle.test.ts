import { describe, expect, it } from 'vitest'
import { programsIn, runsIn, type TerminalSays } from './terminalTitle'

const terminal = (says: Partial<TerminalSays>): TerminalSays => ({
  shell: 'C:\\Program Files\\PowerShell\\7\\pwsh.exe',
  title: null,
  running: [],
  ...says
})

describe('what runs in a terminal', () => {
  it.each<[string, Partial<TerminalSays>, string | null]>([
    ['the program’s title', { title: 'notes.md - VIM', running: ['vim.exe'] }, 'notes.md - VIM'],
    ['the command after the shell’s own path', { title: 'C:\\Windows\\system32\\cmd.exe - npm run dev', running: ['node.exe'] }, 'npm run dev'],
    ['the program’s name when the title is the shell’s', { title: 'C:\\Program Files\\PowerShell\\7\\pwsh.exe', running: ['conhost.exe', 'node.exe'] }, 'node'],
    ['the program’s name when the title says where the shell is', { title: 'MINGW64:/c/work', running: ['vim.exe'] }, 'vim'],
    ['nothing at the prompt, whatever title was left behind', { title: 'npm run dev', running: [] }, null],
    ['the title where what runs is not known', { title: 'htop', running: null }, 'htop'],
    ['nothing where nothing is known', { running: null }, null]
  ])('is %s', (_, says, name) => {
    expect(runsIn(terminal(says))).toBe(name)
  })
})

it('the console Windows starts beside a program is not one the user runs', () => {
  expect(programsIn(terminal({ running: ['conhost.exe', 'node.exe'] }))).toEqual(['node'])
  expect(programsIn(terminal({ running: ['conhost.exe'] }))).toEqual([])
})
