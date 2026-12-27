import { clsx, type ClassValue } from 'clsx'
import { extendTailwindMerge } from 'tailwind-merge'

/**
 * Tailwind's merge, told the names `theme.css` adds. Without them it reads
 * `text-body` as a colour, and drops it as soon as a `text-fg` follows.
 */
const merge = extendTailwindMerge({
  extend: {
    theme: {
      text: ['page', 'title', 'heading', 'strong', 'chat', 'body', 'control', 'secondary', 'label', 'meta', 'code'],
      radius: ['mark', 'small', 'raised', 'well', 'field', 'popup', 'sheet', 'card', 'card-in']
    }
  }
})

/** Conditional classes with later Tailwind utilities winning over earlier ones,
 * so a component's own class can override the one it was handed. */
export function cn(...inputs: ClassValue[]): string {
  return merge(clsx(inputs))
}
