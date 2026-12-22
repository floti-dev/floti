import { type ComponentRef, useRef, useState } from 'react'
import type { TextInput } from 'react-native'
import { nameFrom, parseTarget, sameAddress } from '../hosts/address'
import type { Host, HostAddress } from '../runtime/types'
import { Field } from './Field'

export interface HostDraft {
  readonly target: string
  readonly name: string
}

/** What a draft comes to: a host to save, or what is still wrong with it. */
export function readDraft(
  { target, name }: HostDraft,
  others: readonly Host[]
): { name: string; address: HostAddress } | { error: string } {
  const read = parseTarget(target)
  if ('error' in read) return read
  const known = others.find(({ address }) => sameAddress(address, read.address))
  if (known) return { error: `${known.name} has this SSH target already.` }
  return { name: name.trim() || nameFrom(read.address), address: read.address }
}

interface HostFormProps {
  draft: HostDraft
  others: readonly Host[]
  onChange: (draft: HostDraft) => void
  /** The keyboard's own Done, once the draft can be saved. */
  onDone: () => void
}

/** Where a host is and what it is called. */
export function HostForm({ draft, others, onChange, onDone }: HostFormProps) {
  const name = useRef<ComponentRef<typeof TextInput>>(null)
  // A target half typed is not wrong yet.
  const [left, setLeft] = useState(false)
  const read = readDraft(draft, others)
  const error = 'error' in read && draft.target !== '' && (left || /\s/.test(draft.target.trim())) ? read.error : null
  return (
    <>
      <Field
        label="SSH target"
        help="Your user name there, an @ and the computer’s name or address. A port goes after a colon."
        error={error}
        mono
        value={draft.target}
        onChangeText={(target) => onChange({ ...draft, target })}
        onEndEditing={() => setLeft(true)}
        onSubmitEditing={() => name.current?.focus()}
        placeholder="name@computer"
        autoCapitalize="none"
        autoCorrect={false}
        autoComplete="off"
        keyboardType="email-address"
        returnKeyType="next"
        submitBehavior="submit"
      />
      <Field
        ref={name}
        label="Name"
        value={draft.name}
        onChangeText={(next) => onChange({ ...draft, name: next })}
        onSubmitEditing={() => {
          if (!('error' in read)) onDone()
        }}
        placeholder={'error' in read ? 'What to call it here' : nameFrom(read.address)}
        autoCorrect={false}
        returnKeyType="done"
      />
    </>
  )
}
