import { expect, it } from 'vitest'
import { connectHost, type TransportReceiver } from './client'
import { FrameDecoder, encodeFrame } from './frame'
import { PROTOCOL_VERSION, type Message } from './protocol'

it('subscribes to one topic of a keyed channel, and to the same one again after a gap', async () => {
  const sent: Message[] = []
  const decoder = new FrameDecoder()
  let host!: TransportReceiver
  const connecting = connectHost({
    transport: {
      start: (receiver) => (host = receiver),
      write(bytes) {
        decoder.push(bytes)
        for (let next = decoder.next(); next !== null; next = decoder.next()) if ('message' in next) sent.push(next.message)
      },
      end: () => undefined
    },
    appVersion: 'test',
    capabilities: []
  })
  const say = (message: Message): void => host.data(encodeFrame(message))
  say({ type: 'welcome', protocol: PROTOCOL_VERSION, hostVersion: 'test', capabilities: [], backends: [] } as unknown as Message)
  const connection = await connecting
  const states: unknown[] = []
  connection.subscribe('session:messages', { snapshot: (state) => states.push(state), event: () => undefined }, { hostSessionId: 7 })
  const asked = () => sent.filter((message) => message.type === 'subscribe')
  expect(asked()).toMatchObject([{ channel: 'session:messages', key: { hostSessionId: 7 } }])

  const [first] = asked()
  if (first?.type !== 'subscribe') throw new Error('nothing was subscribed')
  say({ type: 'snapshot', subscription: first.subscription, seq: 1, state: [] } as unknown as Message)
  say({ type: 'event', subscription: first.subscription, seq: 5, payload: [] } as unknown as Message)
  expect(states).toEqual([[]])
  expect(asked()).toMatchObject([{ key: { hostSessionId: 7 } }, { key: { hostSessionId: 7 } }])
})
