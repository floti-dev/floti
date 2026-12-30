import { useEffect, useRef, useState, type JSX } from 'react'
import { AddPhoneDialog } from '@floti/ui'
import type { DevicesHostRef } from './host/devices'
import { NOTHING_YET, type AddPhone as Adding, type Phones } from './host/phones'

export interface AddPhoneProps {
  phones: Phones
  host: DevicesHostRef
  /** Whether `host` is this PC's. */
  thisComputer: boolean
  /** Copies text; resolves false when the clipboard refused it. */
  onCopy: (text: string) => Promise<boolean>
  onClose: () => void
}

/** Add a phone, wired: the code is asked for as this mounts and ended as it goes. */
export function AddPhone({ phones, host, thisComputer, onCopy, onClose }: AddPhoneProps): JSX.Element {
  const [adding, setAdding] = useState(NOTHING_YET)
  const started = useRef<Adding | null>(null)
  // The host as the dialog was opened on it: a later render's is the same one.
  const [opened] = useState(host)
  useEffect(() => {
    const add = phones.add(opened, setAdding)
    started.current = add
    return () => add.close()
  }, [phones, opened])
  return (
    <AddPhoneDialog
      title={thisComputer ? 'Add phone' : `Add phone to ${host.name}`}
      computer={host.name}
      {...adding}
      onCopy={onCopy}
      onRetry={() => started.current?.retry()}
      onClose={onClose}
    />
  )
}
