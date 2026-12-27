import type { JSX, ReactNode } from 'react'

/**
 * Around something that gains from room: in a chat without a side it stands
 * further out than the words on both sides (chat.css), as wide as it needs or,
 * when it is `whole`, as far as anything goes. Elsewhere it is in its place.
 */
export function Reach({ whole = false, children }: { whole?: boolean; children: ReactNode }): JSX.Element {
  return (
    <div data-whole={whole || undefined} className="chat-reach">
      {children}
    </div>
  )
}
