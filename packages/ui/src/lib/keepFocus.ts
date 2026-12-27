import { isInput } from './ownWindow'

const FOCUSABLE = 'a[href], button, input, select, textarea, summary, [tabindex]'

/** What Tab stops at inside `box`, in order. A radio group is one stop: its ticked one. */
function stops(box: HTMLElement): HTMLElement[] {
  const found = [...box.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
    (el) => el.tabIndex >= 0 && !el.matches(':disabled') && (el.checkVisibility?.({ visibilityProperty: true }) ?? true)
  )
  return found.filter(
    (el) =>
      !isInput(el) ||
      el.type !== 'radio' ||
      el.checked ||
      !found.some((other) => isInput(other) && other.type === 'radio' && other.name === el.name && other.checked)
  )
}

/**
 * Keeps Tab inside `box`: from its last stop on to its first and back again,
 * and into it from the page behind. A menu or list a control in it opened
 * elsewhere in the document has keys of its own and is left alone.
 */
export function keepTabInside(box: HTMLElement, event: KeyboardEvent): void {
  if (event.key !== 'Tab' || event.defaultPrevented || event.ctrlKey || event.altKey || event.metaKey) return
  const at = box.ownerDocument.activeElement
  const inside = at !== null && box.contains(at)
  if (!inside && at?.closest('[role="menu"], [role="listbox"]') != null) return
  const all = stops(box)
  const first = all[0]
  const last = all.at(-1)
  if (first === undefined || last === undefined) {
    event.preventDefault()
    return
  }
  const end = event.shiftKey ? first : last
  if (inside && at !== end && !(event.shiftKey && at === box)) return
  event.preventDefault()
  ;(event.shiftKey ? last : first).focus()
}
