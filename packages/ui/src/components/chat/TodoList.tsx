import type { JSX } from 'react'
import type { TodoItem } from '@floti/core/chat'
import { cn } from '../../lib/cn'
import { TodoMark } from './Markdown'

/** An agent's to-dos, each with where it stands. */
export function TodoList({ todos }: { todos: readonly TodoItem[] }): JSX.Element {
  return (
    <ul className="m-0 list-none p-0">
      {todos.map(({ text, state }, index) => (
        // By its place: two may say the same.
        <li key={index} className={cn('flex gap-2 py-1', state === 'done' ? 'text-fg-subtle' : state === 'now' ? 'text-fg' : 'text-fg-muted')}>
          <span role="img" aria-label={state === 'done' ? 'Done' : state === 'now' ? 'Now' : 'To do'} className="grid h-[18px] w-4 shrink-0 place-items-center">
            <TodoMark done={state === 'done'} now={state === 'now'} />
          </span>
          <span className={cn('min-w-0 break-words', state === 'done' && 'line-through')}>{text}</span>
        </li>
      ))}
    </ul>
  )
}
