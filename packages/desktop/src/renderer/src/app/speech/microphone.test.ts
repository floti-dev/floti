import { afterEach, describe, expect, it, vi } from 'vitest'
import { barsOf, loudness } from '@floti/core/speech'
import { microphoneNames, OPEN_WITHIN_MS, openMicrophone, whyNot } from './microphone'

const input = (deviceId: string, label: string) => ({ kind: 'audioinput', deviceId, label })
const DEVICES = [input('default', 'Default - Desk microphone'), input('communications', 'Communications - Desk microphone'), input('d1', 'Desk microphone'), input('d2', 'Headset'), { kind: 'audiooutput', deviceId: 'o1', label: 'Speakers' }]

function system() {
  const stop = vi.fn()
  const track = Object.assign(new EventTarget(), { stop })
  const getUserMedia = vi.fn<(asked: MediaStreamConstraints) => Promise<unknown>>(() => Promise.resolve({ getTracks: () => [track], getAudioTracks: () => [track] }))
  vi.stubGlobal('navigator', { platform: 'Win32', mediaDevices: { getUserMedia, enumerateDevices: () => Promise.resolve(DEVICES) } })
  const port = { onmessage: null as ((event: { data: unknown }) => void) | null, postMessage: () => port.onmessage?.({ data: { sound: new Int16Array([7]).buffer, isLast: true } }) }
  const connect = vi.fn()
  const closed = vi.fn(() => Promise.resolve())
  const addModule = vi.fn(() => Promise.resolve())
  const resume = vi.fn(() => Promise.resolve())
  vi.stubGlobal('AudioContext', function (this: object, { sampleRate }: { sampleRate: number }) {
    expect(sampleRate).toBe(16_000)
    Object.assign(this, { audioWorklet: { addModule }, createMediaStreamSource: () => ({ connect }), resume, close: closed })
  })
  vi.stubGlobal('AudioWorkletNode', function (this: object) {
    Object.assign(this, { port })
  })
  return { stop, track, getUserMedia, closed, addModule, resume }
}
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const on = (): AbortSignal => new AbortController().signal
const nothing = { onPiece: () => undefined, onGone: () => undefined }
const asked = (getUserMedia: ReturnType<typeof system>['getUserMedia']) => getUserMedia.mock.calls.map(([{ audio }]) => (audio as MediaTrackConstraints).deviceId)

describe('the microphone', () => {
  it('is the one of that name, and closed once the last of the sound was handed on', async () => {
    const { getUserMedia, stop, closed, track } = system()
    const heard: number[][] = []
    const onGone = vi.fn()
    const microphone = await openMicrophone('Headset', { onPiece: (piece) => heard.push([...piece]), onGone }, on())
    expect(asked(getUserMedia)).toEqual([{ exact: 'd2' }])
    track.dispatchEvent(new Event('ended'))
    expect(onGone).toHaveBeenCalledOnce()
    await microphone.close()
    expect(heard).toEqual([[7]])
    expect([stop, closed].map((each) => each.mock.calls.length)).toEqual([1, 1])
  })

  it('is the system’s own when that one is gone, before it is asked for or as it is', async () => {
    const { getUserMedia } = system()
    await openMicrophone('Old microphone', nothing, on())
    getUserMedia.mockRejectedValueOnce(new DOMException('', 'OverconstrainedError'))
    await openMicrophone('Headset', nothing, on())
    await openMicrophone(null, nothing, on())
    expect(asked(getUserMedia)).toEqual([undefined, { exact: 'd2' }, undefined, undefined])
  })

  it('is not left on when its sound cannot be read', async () => {
    const { addModule, stop } = system()
    addModule.mockRejectedValueOnce(new Error('no such file'))
    await expect(openMicrophone(null, nothing, on())).rejects.toThrow('no such file')
    expect(stop).toHaveBeenCalledOnce()
  })

  const never = (): Promise<never> => new Promise(() => undefined)

  it.each(['addModule', 'resume'] as const)('is turned off at once when it is cancelled while %s stalls', async (step) => {
    const made = system()
    made[step].mockImplementationOnce(never)
    const cancel = new AbortController()
    const opening = openMicrophone(null, nothing, cancel.signal)
    await vi.waitFor(() => expect(made[step]).toHaveBeenCalled())
    expect(made.stop).not.toHaveBeenCalled()
    cancel.abort()
    expect(made.stop).toHaveBeenCalled()
    expect(made.closed).toHaveBeenCalled()
    await expect(opening).rejects.toThrow()
  })

  it('is stopped as it comes when the system gives it after the cancel', async () => {
    const { getUserMedia, stop, track, addModule } = system()
    let give: (stream: unknown) => void = () => undefined
    getUserMedia.mockImplementationOnce(() => new Promise((resolve) => (give = resolve)))
    const cancel = new AbortController()
    const opening = openMicrophone(null, nothing, cancel.signal)
    await vi.waitFor(() => expect(getUserMedia).toHaveBeenCalled())
    cancel.abort()
    await expect(opening).rejects.toThrow()
    give({ getTracks: () => [track], getAudioTracks: () => [track] })
    await vi.waitFor(() => expect(stop).toHaveBeenCalled())
    expect(addModule).not.toHaveBeenCalled()
  })

  it('is not asked for once it was cancelled, and turned off when that comes later', async () => {
    const { getUserMedia, stop } = system()
    await expect(openMicrophone('Headset', nothing, AbortSignal.abort())).rejects.toThrow()
    expect(getUserMedia).not.toHaveBeenCalled()
    const cancel = new AbortController()
    await openMicrophone(null, nothing, cancel.signal)
    cancel.abort()
    expect(stop).toHaveBeenCalled()
  })

  it('is given up after a while, and says so', async () => {
    vi.useFakeTimers()
    const { resume, stop } = system()
    resume.mockImplementationOnce(never)
    const refused = expect(openMicrophone(null, nothing, on())).rejects.toThrow('The microphone could not be opened. Another program may be using it.')
    await vi.advanceTimersByTimeAsync(OPEN_WITHIN_MS - 1)
    expect(stop).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(1)
    await refused
    expect(stop).toHaveBeenCalled()
  })

  it('says why there is none, and where that is changed', () => {
    system()
    const why = (name: string): string => whyNot(new DOMException('', name))
    expect(why('NotAllowedError')).toBe('Windows does not let Floti use the microphone. Allow it in Windows Settings, under Privacy & security, Microphone.')
    expect(why('NotFoundError')).toBe('There is no microphone.')
    expect(why('NotReadableError')).toBe('The microphone could not be opened. Another program may be using it.')
  })

  it('is listed once by its own name', async () => {
    system()
    expect(await microphoneNames()).toEqual(['Desk microphone', 'Headset'])
  })
})

it('is drawn as loud as it is', () => {
  const at = (level: number): Int16Array => new Int16Array(100).fill(level)
  expect(loudness(new Int16Array())).toBe(0)
  expect(loudness(at(0))).toBe(0)
  expect(loudness(at(30_000))).toBe(1)
  expect(loudness(at(1000))).toBeGreaterThan(loudness(at(300)))
  expect(barsOf(new Int16Array([...at(0), ...at(30_000)]))).toEqual([0, 1])
})
