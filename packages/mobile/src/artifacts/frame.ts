/**
 * The app's own page around an artifact's. It holds the artifact's in a frame
 * with no origin, takes nothing it says, and tells the app once it has loaded.
 */

/** White is under a page that says nothing of its ground, as in a browser. A page that is dark, or has a ground, draws its own over it. */
const STYLE =
  'html,body{height:100%;margin:0;overflow:hidden;background:transparent}' +
  'iframe{display:block;width:100%;height:100%;border:0;background:#fff}'

const HEAD =
  '<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1, interactive-widget=resizes-content">' +
  `<style>${STYLE}</style>`

/** What makes the frame. Until its page has drawn, a frame is white. */
const scriptFor = (address: string) => `(() => {
  const frame = document.createElement('iframe')
  frame.setAttribute('sandbox', 'allow-scripts')
  frame.referrerPolicy = 'no-referrer'
  frame.style.visibility = 'hidden'
  frame.addEventListener('load', () => {
    frame.style.visibility = 'visible'
    flotiApp.postMessage(new ArrayBuffer(1))
  })
  frame.src = ${JSON.stringify(address).replaceAll('<', '\\u003c')}
  document.body.append(frame)
})()`

/** The page and what runs beside it, as the page view takes them: an iPhone runs the script apart from the page. */
export function frameFor(os: 'android' | 'ios', address: string): { readonly wrapper: string; readonly script: string } {
  const script = scriptFor(address)
  if (os === 'ios') return { wrapper: `<!doctype html><html><head>${HEAD}</head><body></body></html>`, script }
  return { wrapper: `<!doctype html><html><head>${HEAD}</head><body><script>${script}</script></body></html>`, script: '' }
}
