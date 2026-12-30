import { useState, type JSX } from 'react'
import { TextInput } from '../Field'
import { Action } from '../SettingsKit'
import { dataHook } from './rows'

/**
 * A path, typed or pasted, where a file picker cannot help: a shell the
 * system dialog will not hand over (an app execution alias - PowerShell 7
 * from the Microsoft Store is one), or anything on a host on another
 * computer, which this PC's picker cannot browse. The host checks it; a
 * refused one keeps the text and says why under it, and a kept one clears the
 * field, the list above now showing it.
 */
export function TypedPathField({
  label,
  placeholder,
  action,
  mark,
  onPath
}: {
  /** The field's accessible name. */
  label: string
  placeholder: string
  /** The button's word: Use, Add. */
  action: string
  /** The hooks a driver reaches it by: `<mark>-path`, `<mark>-use` and `<mark>-problem`. */
  mark: string
  /** Resolves with why the path was refused, or null once it is kept. */
  onPath: (path: string) => Promise<string | null>
}): JSX.Element {
  const [draft, setDraft] = useState('')
  const [problem, setProblem] = useState<string | null>(null)
  const [checking, setChecking] = useState(false)
  const path = draft.trim()

  const submit = (): void => {
    if (path === '' || checking) return
    setChecking(true)
    void onPath(path)
      .then((refused) => {
        setProblem(refused)
        if (refused === null) setDraft('')
      })
      .finally(() => setChecking(false))
  }

  return (
    <>
      <div className="flex items-center gap-2">
        <TextInput
          mono
          {...dataHook(`${mark}-path`)}
          aria-label={label}
          aria-invalid={problem !== null}
          placeholder={placeholder}
          spellCheck={false}
          value={draft}
          onChange={(e) => {
            setDraft(e.target.value)
            setProblem(null)
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') submit()
            if (e.key === 'Escape') {
              setDraft('')
              setProblem(null)
            }
          }}
          className="h-[30px] flex-1 placeholder:font-sans"
        />
        <Action {...dataHook(`${mark}-use`)} onClick={submit} disabled={path === '' || checking}>
          {action}
        </Action>
      </div>
      {problem !== null && (
        <p
          role="alert"
          {...dataHook(`${mark}-problem`)}
          className="mt-1.5 text-meta leading-[1.5] break-words text-danger select-text"
        >
          {problem}
        </p>
      )}
    </>
  )
}
