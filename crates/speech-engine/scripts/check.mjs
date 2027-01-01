// Talks to a built speech engine as the Floti host does, with the real model.
//
//   node check.mjs <program> <the model's folder> [--packed <folder>] [--pace <times>] [--show] [--without-marks] <sound>...
//     sends each sound as a text of its own, in frames of 100 ms, and prints
//     how long the text took after the finish. A sound is a WAV file of one
//     channel and 16 bits, or several joined by `+`, said one after the other.
//     One the model was published with must give the words written here. Sent
//     as fast as the program reads, or --pace times as fast as it was said.
//     --packed gives the program a folder its `pack` wrote, too. Then sounds
//     with nobody talking, and the words of the last text marked; a model that
//     has nothing to mark them with fails, but for --without-marks.
//
//   node check.mjs <program> <the model's folder> --damaged <a new folder>
//     gives it a model with a file missing, and with a damaged one, linked
//     from the model's folder, and wants it to say so and end; and closes its
//     input while it loads, and wants it to end at once.
//
//   node check.mjs <program> none
//     gives it no model, and wants it to say so and end; and `pack` too little,
//     and wants the exit code for that.
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { linkSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'

const RATE = 16_000
const [BEGIN, SOUND, FINISH, MARK, LOADED, TEXT, FAILED, TAGS] = [1, 2, 3, 5, 65, 66, 67, 68]
/** The bytes of one tag (src/tags.rs). */
const TAG = 7

/**
 * What the model writes for its own test sounds. How its numbers are rounded
 * hangs on the processor, and in the Spanish one a word comes out differently.
 */
const SAID = {
  de: ['alles hat ein ende nur die wurst hat zwei'],
  en: ['ask not what your country can do for you ask what you can do for your country'],
  es: [
    'no preguntes qué puede hacer tu país por ti pregunta qué puedes hacer king por tu país',
    'no preguntes qué puede hacer tu país por ti pregunta qué puedes hacer tú por tu país',
    'no preguntes qué puede hacer tu país por ti pregunta qué puedes hacer por tu país'
  ],
  fr: ['ne vous demandez pas ce que votre pays peut faire pour vous demandez vous plutôt ce que vous pouvez faire pour lui']
}

/** The words of a text, without its signs and capitals, which hang on how the sound was made 16 kHz. */
const words = (text) => text.toLowerCase().match(/\p{L}+/gu)?.join(' ') ?? ''

/** The samples of a WAV file, 16,000 a second. */
function samplesOf(file) {
  const bytes = readFileSync(file)
  let rate = 0
  for (let at = 12; at + 8 <= bytes.length; ) {
    const [kind, size] = [bytes.toString('latin1', at, at + 4), bytes.readUInt32LE(at + 4)]
    const body = bytes.subarray(at + 8, at + 8 + size)
    if (kind === 'fmt ') {
      if (body.readUInt16LE(2) !== 1 || body.readUInt16LE(14) !== 16) throw new Error(`${file} is not one channel of 16 bits`)
      rate = body.readUInt32LE(4)
    }
    if (kind === 'data') return resampled(Int16Array.from({ length: body.length >> 1 }, (_, i) => body.readInt16LE(i * 2)), rate)
    at += 8 + size + (size % 2)
  }
  throw new Error(`${file} has no sound`)
}

/** `sound` at 16,000 samples a second, through a low-pass filter. */
function resampled(sound, rate) {
  if (rate === RATE) return sound
  const cutoff = Math.min(1, RATE / rate) * 0.95
  const reach = Math.ceil(24 / cutoff)
  return Int16Array.from({ length: Math.floor((sound.length * RATE) / rate) }, (_, i) => {
    const middle = (i * rate) / RATE
    let sum = 0
    for (let at = Math.max(0, Math.ceil(middle - reach)); at <= Math.min(sound.length - 1, middle + reach); at++) {
      const x = (at - middle) * cutoff
      const wave = x === 0 ? 1 : Math.sin(Math.PI * x) / (Math.PI * x)
      sum += sound[at] * cutoff * wave * (0.5 + 0.5 * Math.cos((Math.PI * (at - middle)) / reach))
    }
    return Math.max(-32_768, Math.min(32_767, Math.round(sum)))
  })
}

function frame(kind, bytes = Buffer.alloc(0)) {
  const head = Buffer.alloc(5)
  head.writeUInt32LE(bytes.length)
  head[4] = kind
  return Buffer.concat([head, bytes])
}

/** A running engine: `send` a frame, wait for what it `says` next (null at its end), and for its exit code. */
function start(program, model, packed) {
  const child = spawn(resolve(program), packed === undefined ? [model] : [model, packed], { windowsHide: true })
  let [bytes, errors, over] = [Buffer.alloc(0), '', false]
  const [said, waiting] = [[], []]
  const say = (what) => (waiting.length > 0 ? waiting.shift()(what) : said.push(what))
  child.stdout.on('data', (more) => {
    bytes = Buffer.concat([bytes, more])
    while (bytes.length >= 5 && bytes.length >= 5 + bytes.readUInt32LE(0)) {
      const end = 5 + bytes.readUInt32LE(0)
      say({ kind: bytes[4], bytes: bytes.subarray(5, end), words: bytes.toString('utf8', 5, end) })
      bytes = bytes.subarray(end)
    }
  })
  child.stdout.on('end', () => {
    over = true
    say(null)
  })
  child.stderr.on('data', (more) => (errors += more))
  // One that has ended does not take what is still sent.
  child.stdin.on('error', () => {})
  const exited = new Promise((done, failed) => child.on('exit', (code, signal) => done(code ?? signal)).on('error', failed))
  return {
    exited,
    pid: child.pid,
    errors: () => errors,
    send: (kind, body) => child.stdin.write(frame(kind, body)),
    close: () => child.stdin.end(),
    says: () => (said.length > 0 ? Promise.resolve(said.shift()) : over ? Promise.resolve(null) : new Promise((done) => waiting.push(done)))
  }
}

/** The most memory process `pid` has had at once, in MB; on macOS what it has now. */
function memory(pid) {
  if (process.platform === 'win32') {
    const peak = execFileSync('powershell', ['-NoProfile', '-Command', `(Get-Process -Id ${pid}).PeakWorkingSet64`], { windowsHide: true })
    return Math.round(Number(peak) / 2 ** 20)
  }
  if (process.platform === 'linux') return Math.round(Number(/VmHWM:\s+(\d+)/.exec(readFileSync(`/proc/${pid}/status`, 'utf8'))[1]) / 1024)
  return Math.round(Number(execFileSync('ps', ['-o', 'rss=', '-p', String(pid)])) / 1024)
}

function want(what, is) {
  if (!is) throw new Error(what)
}

const BEGINS = Buffer.from([0, 1, RATE & 255, RATE >> 8, 0, 0])

/** Sounds of some seconds with nobody talking, of which the program must make an end. */
function empty() {
  const made = (seconds, sample) => Int16Array.from({ length: seconds * RATE }, (_, at) => sample(at))
  let seed = 1
  const noise = () => ((seed = (seed * 48_271) % 2_147_483_647) / 2_147_483_647) * 2 - 1
  return {
    silence: made(20, () => 0),
    'a quiet room': made(20, () => noise() * 20),
    noise: made(35, () => noise() * 9_000),
    'a tone': made(20, (at) => Math.sin(at / 6) * 8_000)
  }
}

async function sounds(program, model, files, { pace, show, packed, marks }) {
  const begun = performance.now()
  const engine = start(program, model, packed)
  const first = await engine.says()
  want(`it did not load: ${first?.words ?? engine.errors()}`, first?.kind === LOADED)
  console.log(`version ${first.words}`)
  console.log(`loaded in ${Math.round(performance.now() - begun)} ms, ${memory(engine.pid)} MB`)
  // As short as a sound can be: one loud sample.
  engine.send(BEGIN, BEGINS)
  engine.send(SOUND, Buffer.from([0, 64]))
  engine.send(FINISH)
  want('it did not take a short sound', (await engine.says())?.kind === TEXT)
  let last = ''
  for (const named of files) {
    const parts = named.split('+').map(samplesOf)
    const all = Buffer.concat(parts.map((part) => Buffer.from(part.buffer, part.byteOffset, part.byteLength)))
    const from = performance.now()
    engine.send(BEGIN, BEGINS)
    for (let at = 0; at < all.length; at += RATE / 5) {
      const due = from + (pace > 0 ? (at / 2 / RATE / pace) * 1000 : 0) - performance.now()
      if (due > 0) await new Promise((done) => setTimeout(done, due))
      engine.send(SOUND, all.subarray(at, at + RATE / 5))
    }
    const finished = performance.now()
    engine.send(FINISH)
    const answer = await engine.says()
    const took = Math.round(performance.now() - finished)
    const name = named.split('+').map((file) => basename(file, '.wav')).join('+')
    want(`${name}: ${answer?.words ?? engine.errors()}`, answer?.kind === TEXT)
    console.log(`${name}: ${(all.length / 2 / RATE).toFixed(1)} s, text after ${took} ms, ${memory(engine.pid)} MB`)
    if (show) console.log(answer.words)
    want(`${name} gave no text`, answer.words !== '')
    want(`${name} gave other words: ${answer.words}`, SAID[name]?.includes(words(answer.words)) ?? true)
    want('its standard error holds the text', !engine.errors().includes(answer.words))
    last = answer.words
  }
  for (const [name, sound] of Object.entries(empty())) {
    const from = performance.now()
    engine.send(BEGIN, BEGINS)
    engine.send(SOUND, Buffer.from(sound.buffer).subarray(0, 2 ** 20))
    engine.send(SOUND, Buffer.from(sound.buffer).subarray(2 ** 20))
    engine.send(FINISH)
    const answer = await engine.says()
    want(`${name}: ${answer?.words ?? engine.errors()}`, answer?.kind === TEXT)
    console.log(`${name}: ${answer.words.length} letters, after ${Math.round(performance.now() - from)} ms`)
  }
  if (marks) {
    const from = performance.now()
    last ||= 'So we meet on Monday, no wait, on Tuesday.'
    engine.send(MARK, Buffer.from(last))
    const answer = await engine.says()
    const count = last.split(/\s+/).length
    want(`the words were not marked: ${answer?.words}`, answer?.kind === TAGS && answer.bytes[0] === 1 && answer.bytes.length === 1 + TAG * count)
    console.log(`${count} words marked in ${Math.round(performance.now() - from)} ms`)
  }
  engine.close()
  want('it did not end well', (await engine.exited) === 0)
}

async function damaged(program, model, folder) {
  const cases = { missing: ['joiner.int8.onnx', null], cut: ['decoder.int8.onnx', 1000], junk: ['tokens.txt', 'x\n'], 'no words': ['tokens.txt', ''] }
  const part = readdirSync(model).find((each) => /^encoder-1\..*onnx$/.test(each))
  if (part) cases['a part missing'] = [part, null]
  // Those before it fit together, so only loading them tells.
  const parts = readdirSync(model).filter((each) => /^encoder-\d+\..*onnx$/.test(each))
  const last = parts.sort((a, b) => parseInt(a.slice(8)) - parseInt(b.slice(8))).at(-1)
  if (last) cases['the last part missing'] = [last, null]
  for (const [name, [file, change]] of Object.entries(cases)) {
    // A folder as a user's may be called.
    const made = join(folder, `é 日本 ${name}`)
    mkdirSync(made, { recursive: true })
    for (const each of readdirSync(model).filter((each) => each !== file && /\.(onnx|weights|txt|json|npz)$/.test(each))) linkSync(join(model, each), join(made, each))
    if (change !== null) writeFileSync(join(made, file), typeof change === 'number' ? readFileSync(join(model, file)).subarray(0, change) : change)
    const engine = start(program, made)
    const said = await engine.says()
    console.log(`${name}: ${said?.words} (exit ${await engine.exited})`)
    want(`${name}: it did not say why: ${engine.errors()}`, said?.kind === FAILED && said.words.startsWith('The speech model'))
    want(`${name}: it said more`, (await engine.says()) === null)
    want(`${name}: it ended as if all were well`, (await engine.exited) === 1)
  }
  const engine = start(program, model)
  await new Promise((done) => setTimeout(done, 300))
  const closed = performance.now()
  engine.close()
  want('it did not end well while it loaded', (await engine.exited) === 0)
  console.log(`ended ${Math.round(performance.now() - closed)} ms after its input, while it loaded`)
}

/** Without a model it says so, which shows that it starts. */
async function none(program) {
  const { status, stderr } = spawnSync(resolve(program), ['pack', 'a model'], { encoding: 'utf8', windowsHide: true })
  want(`pack without a folder ended with ${status}: ${stderr}`, status === 2 && stderr.startsWith('usage'))
  const engine = start(program, 'no such folder')
  const said = await engine.says()
  console.log(`without a model: ${said?.words} (exit ${await engine.exited})`)
  want(`it did not say that it has none: ${engine.errors()}`, said?.kind === FAILED && said.words.includes('missing'))
  want('it ended as if all were well', (await engine.exited) === 1)
}

const [program, model, ...rest] = process.argv.slice(2)
const option = (name) => (rest.includes(name) ? rest.splice(rest.indexOf(name), 2)[1] : undefined)
const [folder, packed, pace] = [option('--damaged'), option('--packed'), Number(option('--pace') ?? 0)]
const flag = (name) => rest.includes(name) && rest.splice(rest.indexOf(name), 1).length > 0
const [show, marks] = [flag('--show'), !flag('--without-marks')]
if (model === undefined) {
  console.error('usage: node check.mjs <program> none | <program> <model folder> [--packed <folder>] [--pace <times>] [--show] [--without-marks] <sound>... | --damaged <new folder>')
  process.exit(2)
}
if (model === 'none') await none(program)
else if (folder !== undefined) await damaged(program, model, folder)
else await sounds(program, model, rest, { pace, show, packed, marks })
