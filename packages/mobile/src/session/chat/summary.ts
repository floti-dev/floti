/**
 * Whether what a tool was called on is a path, whose end says the most: the
 * file is there. A command and a web address say it at their start.
 */
export function isPath(summary: string): boolean {
  if (/^[a-z][a-z\d+.-]+:\/\//i.test(summary)) return false
  // One that begins as a path may have spaces in it, unless what follows is an option.
  if (/^(?:[a-z]:)?[\\/]|^~[\\/]|^\.{1,2}[\\/]/i.test(summary)) return !/\s-|[|&;<>]/.test(summary)
  return /^\S*[\\/]\S*$/.test(summary)
}
