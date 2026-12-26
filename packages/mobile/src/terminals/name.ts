import { programName, runsIn, type TerminalSays } from '../../../core/src/terminals/title'

/** What a plain terminal is called: what runs in it, which at the prompt is its shell. Its folder stands beside it. */
export const terminalName = (terminal: TerminalSays): string => runsIn(terminal) ?? programName(terminal.shell)
