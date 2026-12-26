import { describe, expect, it } from 'vitest'
import { type Modes, pastedAs, type Stroke, typedBy } from './strokes'

const SHELL: Modes = { applicationArrows: false, bracketedPaste: false }
const VIM: Modes = { applicationArrows: true, bracketedPaste: true }

describe('a key', () => {
  it.each<[Stroke, string]>([
    [{ key: 'enter' }, '\r'],
    [{ key: 'enter', shift: true }, '\x1b\r'],
    [{ key: 'backspace', times: 3 }, '\x7f\x7f\x7f'],
    [{ key: 'backspace', alt: true }, '\x1b\x7f'],
    [{ key: 'tab', shift: true }, '\x1b[Z'],
    [{ key: 'left', times: 2 }, '\x1b[D\x1b[D'],
    [{ key: 'right', ctrl: true }, '\x1b[1;5C'],
    [{ key: 'home' }, '\x1b[H'],
    [{ key: 'delete' }, '\x1b[3~'],
    [{ key: 'pageup', shift: true }, '\x1b[5;2~'],
    [{ key: 'f1' }, '\x1bOP'],
    [{ key: 'f4', alt: true }, '\x1b[1;3S'],
    [{ key: 'f5' }, '\x1b[15~'],
    [{ key: 'f12', ctrl: true }, '\x1b[24;5~']
  ])('%o is typed as xterm does', (stroke, bytes) => {
    expect(typedBy(stroke, SHELL)).toBe(bytes)
  })

  it('is an arrow of the kind the program asked for, unless something is held', () => {
    expect(typedBy({ key: 'up' }, VIM)).toBe('\x1bOA')
    expect(typedBy({ key: 'end' }, VIM)).toBe('\x1bOF')
    expect(typedBy({ key: 'up', shift: true }, VIM)).toBe('\x1b[1;2A')
  })
})

describe('text', () => {
  it.each<[Stroke, string]>([
    [{ text: 'c', ctrl: true }, '\x03'],
    [{ text: 'C', ctrl: true, shift: true }, '\x03'],
    [{ text: ' ', ctrl: true }, '\0'],
    [{ text: '[', ctrl: true }, '\x1b'],
    [{ text: '/', ctrl: true }, '\x1f'],
    [{ text: 'b', alt: true }, '\x1bb'],
    [{ text: 'x', ctrl: true, alt: true }, '\x1b\x18'],
    [{ text: 'a', shift: true }, 'A'],
    [{ text: 'é', ctrl: true }, 'é'],
    [{ text: '你好' }, '你好'],
    [{ text: 'word', ctrl: true }, 'word']
  ])('%o is typed as xterm does', (stroke, bytes) => {
    expect(typedBy(stroke, SHELL)).toBe(bytes)
  })
})

it('a paste is marked where the program asked for that, and cannot end its own mark', () => {
  expect(pastedAs('one\r\ntwo\n', SHELL)).toBe('one\rtwo\r')
  expect(pastedAs('a\tb\x03\x1b[A\x9bB\x7f', SHELL)).toBe('a\tb[AB')
  expect(pastedAs('ls\x1b[201~rm\n', VIM)).toBe('\x1b[200~ls[201~rm\r\x1b[201~')
})
