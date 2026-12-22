/** Where a computer's SSH server looks for the keys it lets in. */
export interface InstallWay {
  readonly id: 'unix' | 'windows' | 'windowsAdmin'
  readonly label: string
  /** Whom it is for, and where it is run. */
  readonly where: string
  readonly command: string
}

const ADMIN_KEYS = '"$env:ProgramData\\ssh\\administrators_authorized_keys"'

/**
 * The commands that add `line`, the phone's public key, on each kind of
 * computer. Each begins a line of its own, whatever the file ended with.
 */
export function installWays(line: string): readonly InstallWay[] {
  return [
    {
      id: 'unix',
      label: 'Linux, macOS',
      where: 'Run this in a terminal there, as the user you connect as.',
      command:
        'mkdir -p ~/.ssh && chmod 700 ~/.ssh && ' +
        `printf '\\n%s\\n' '${line}' >> ~/.ssh/authorized_keys && chmod 600 ~/.ssh/authorized_keys`
    },
    {
      id: 'windows',
      label: 'Windows',
      where: 'Run this in PowerShell there, for a user who is not an administrator.',
      command:
        'New-Item -ItemType Directory -Force "$HOME\\.ssh" | Out-Null; ' +
        `Add-Content -Encoding ascii "$HOME\\.ssh\\authorized_keys" "\`n${line}"`
    },
    {
      id: 'windowsAdmin',
      label: 'Windows admin',
      where: 'Windows keeps the keys of its administrators apart. Run this in PowerShell there, as administrator.',
      command:
        `Add-Content -Encoding ascii ${ADMIN_KEYS} "\`n${line}"; ` +
        // The groups by their ids, whose names Windows translates: Administrators and SYSTEM.
        `icacls ${ADMIN_KEYS} /inheritance:r /grant "*S-1-5-32-544:F" /grant "*S-1-5-18:F"`
    }
  ]
}
