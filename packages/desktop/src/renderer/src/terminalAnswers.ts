import type { IDisposable, Terminal } from '@xterm/xterm'

/**
 * What a program asks of its terminal - what it is, where the cursor is, what
 * a colour is - xterm answers by itself, as keys typed. A program shown on two
 * computers would hear two answers and read the second as typing, so the host
 * names one terminal to answer, and the others keep still.
 *
 * Every question xterm answers is caught here while `mute` says so. A
 * sequence that sets something rather than asks goes on to xterm.
 */
export function answerNothingWhile(term: Terminal, mute: () => boolean): IDisposable {
  const { parser } = term
  const asks = [
    // What it is (DA1, DA2).
    parser.registerCsiHandler({ final: 'c' }, mute),
    parser.registerCsiHandler({ prefix: '>', final: 'c' }, mute),
    // Its status and where the cursor is (DSR).
    parser.registerCsiHandler({ final: 'n' }, mute),
    parser.registerCsiHandler({ prefix: '?', final: 'n' }, mute),
    // Whether a mode is on (DECRQM).
    parser.registerCsiHandler({ intermediates: '$', final: 'p' }, mute),
    parser.registerCsiHandler({ prefix: '?', intermediates: '$', final: 'p' }, mute),
    // A setting's value (DECRQSS).
    parser.registerDcsHandler({ intermediates: '$', final: 'q' }, mute),
    // Its colours: a `?` asks for one, anything else sets it.
    ...[4, 10, 11, 12].map((ident) =>
      parser.registerOscHandler(ident, (body) => mute() && body.split(';').includes('?'))
    )
  ]
  return {
    dispose: () => {
      for (const each of asks) each.dispose()
    }
  }
}
