import { expect, it } from 'vitest'
import { isPath } from './summary'

it('tells a path from a command, a pattern and an address', () => {
  for (const path of ['src/cart/total.ts', '/srv/shop/a b/total.ts', 'C:\\shop\\my files\\total.ts', '~/shop/total.ts', '../total.ts'])
    expect(isPath(path), path).toBe(true)
  for (const other of ['pnpm test src/cart', './build.sh --all src/x', '/bin/ls | wc', 'placeOrder', 'https://example.com/a/b', ''])
    expect(isPath(other), other).toBe(false)
})
