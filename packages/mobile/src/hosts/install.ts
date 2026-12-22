/** One kind of computer, and what is run on it to let the phone in. */
export interface InstallWay {
  readonly id: 'unix' | 'windows'
  readonly label: string
  /** Where the command is run. */
  readonly where: string
  readonly command: string
}

const ADMIN_KEYS = '"$env:ProgramData\\ssh\\administrators_authorized_keys"'

/**
 * The commands that add `line`, the phone's public key, on each kind of
 * computer, `on` being what this one is called. Each begins a line of its own,
 * whatever the file ended with.
 */
export function installWays(line: string, on: string): readonly InstallWay[] {
  const user =
    'New-Item -ItemType Directory -Force "$HOME\\.ssh" | Out-Null; ' +
    `Add-Content -Encoding ascii "$HOME\\.ssh\\authorized_keys" "\`n${line}"`
  // The groups by their ids, whose names Windows translates: Administrators and SYSTEM.
  const admin =
    `Add-Content -Encoding ascii ${ADMIN_KEYS} "\`n${line}"; ` +
    `icacls ${ADMIN_KEYS} /inheritance:r /grant "*S-1-5-32-544:F" /grant "*S-1-5-18:F"`
  return [
    {
      id: 'unix',
      label: 'Linux, macOS',
      where: `Run this once on ${on}.`,
      command:
        'mkdir -p ~/.ssh && chmod 700 ~/.ssh && ' +
        `printf '\\n%s\\n' '${line}' >> ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys`
    },
    {
      id: 'windows',
      label: 'Windows',
      where: `Run this once in PowerShell on ${on}. If you’re an admin there, open it as administrator.`,
      // Windows keeps the keys of its administrators apart, and lists the group for one who is not elevated too.
      command: `if ((whoami /groups) -match 'S-1-5-32-544') { ${admin} } else { ${user} }`
    }
  ]
}
