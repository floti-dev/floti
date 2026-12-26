/**
 * The two looks of a segment, for a control `Segmented` does not fit (DESIGN.md
 * 4): the chosen one has the chosen fill, and it answers the pointer with more
 * of the same rather than with the grey of an unchosen one.
 */
export const SEGMENT_ON = 'bg-chosen text-fg hover:bg-chosen-hover'
export const SEGMENT_OFF = 'text-fg-muted hover:bg-fill-faint hover:text-fg active:bg-fill'
