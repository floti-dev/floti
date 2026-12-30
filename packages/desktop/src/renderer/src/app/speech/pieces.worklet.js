/* global AudioWorkletProcessor, registerProcessor */

/** A tenth of a second at 16 kHz. */
const PIECE = 1600

/**
 * Cuts what the microphone gives into pieces of 16-bit samples and sends each
 * as it fills. Asked for the rest, it sends what it has, and nothing after it.
 */
class Pieces extends AudioWorkletProcessor {
  constructor() {
    super()
    this.piece = new Int16Array(PIECE)
    this.filled = 0
    this.isOver = false
    this.port.onmessage = () => {
      this.isOver = true
      this.send(true)
    }
  }

  send(isLast) {
    const sound = this.piece.slice(0, this.filled).buffer
    this.filled = 0
    this.port.postMessage({ sound, isLast }, [sound])
  }

  process([input]) {
    if (this.isOver) return false
    for (const sample of input[0] ?? []) {
      this.piece[this.filled++] = Math.round(Math.max(-1, Math.min(1, sample)) * 32767)
      if (this.filled === PIECE) this.send(false)
    }
    return true
  }
}

registerProcessor('floti-pieces', Pieces)
