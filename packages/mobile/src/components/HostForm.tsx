import { type ComponentRef, useRef, useState } from 'react'
import type { TextInput } from 'react-native'
import { nameFrom, parseTarget } from '../hosts/address'
import { sameAddress } from '../runtime/place'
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
  const known = others.find(({ address }) => address && sameAddress(address, read.address))
  if (known) return { error: `${known.name} already has this SSH target.` }
  return { name: name.trim() || nameFrom(read.address), address: read.address }
}

interface TargetFieldProps {
  draft: HostDraft
  others: readonly Host[]
  onChange: (draft: HostDraft) => void
  /** The keyboard's own key: `next` goes on to another field, and `done` is the last. */
  returnKey: 'next' | 'done'
  onReturn: () => void
}

/** Where a host is. */
export function TargetField({ draft, others, onChange, returnKey, onReturn }: TargetFieldProps) {
  // A target half typed is not wrong yet.
  const [left, setLeft] = useState(false)
  const read = readDraft(draft, others)
  const error = 'error' in read && draft.target !== '' && (left || /\s/.test(draft.target.trim())) ? read.error : null
  return (
    <Field
      label="SSH target"
      error={error}
      mono
      value={draft.target}
      onChangeText={(target) => onChange({ ...draft, target })}
      onEndEditing={() => setLeft(true)}
      onSubmitEditing={onReturn}
      placeholder="you@computer"
      autoCapitalize="none"
      autoCorrect={false}
      autoComplete="off"
      keyboardType="email-address"
      returnKeyType={returnKey}
      submitBehavior={returnKey === 'next' ? 'submit' : 'blurAndSubmit'}
    />
  )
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
  const read = readDraft(draft, others)
  return (
    <>
      <TargetField
        draft={draft}
        others={others}
        onChange={onChange}
        returnKey="next"
        onReturn={() => name.current?.focus()}
      />
      <Field
        ref={name}
        label="Name"
        value={draft.name}
        onChangeText={(next) => onChange({ ...draft, name: next })}
        onSubmitEditing={() => {
          if (!('error' in read)) onDone()
        }}
        placeholder={'error' in read ? undefined : nameFrom(read.address)}
        autoCorrect={false}
        returnKeyType="done"
      />
    </>
  )
}
