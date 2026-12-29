/** The time alone today, and with its day on any other. */
export function timeOf(at: number): string {
  const then = new Date(at)
  const time = then.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })
  return then.toDateString() === new Date().toDateString() ? time : `${then.toLocaleDateString(undefined, { day: 'numeric', month: 'short' })}, ${time}`
}
