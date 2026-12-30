package dev.floti.microphone

import android.annotation.SuppressLint
import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Handler
import android.os.Looper
import kotlin.concurrent.thread
import kotlinx.coroutines.channels.Channel

private const val RATE = 16_000
private const val BYTES_A_SECOND = 2 * RATE

/** A tenth of a second. */
private const val PIECE = BYTES_A_SECOND / 10

/** Five seconds. With as much untaken, whoever took it is gone. */
private const val MOST_PIECES = 50

/**
 * The microphone while it is open. Its sound is in memory, until it is taken.
 * It closes by itself once nobody takes it any more.
 */
internal class Listening(context: Context) {
  private val pieces = Channel<ByteArray>(MOST_PIECES)
  private val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager

  /**
   * What else plays is quiet meanwhile. A call that rings takes this away, which it
   * would not from one that is exclusive.
   */
  private val quiet = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
    .setAudioAttributes(
      AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_ASSISTANT)
        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
        .build()
    )
    .setOnAudioFocusChangeListener(::onFocus, Handler(Looper.getMainLooper()))
    .build()
  private val recorder = open()

  /** Only under the recorder's lock, as are its start, stop and release. */
  private var isOver = false

  init {
    // It is refused during a call.
    val isGiven = audio.requestAudioFocus(quiet) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
    if (!isGiven || !start()) {
      release()
      throw NotOpened()
    }
    thread(name = "floti-microphone") { hear() }
  }

  /** Whether it listens now. The sound may have been taken away before it began. */
  private fun start(): Boolean = synchronized(recorder) {
    if (!isOver) runCatching { recorder.startRecording() }
    recorder.recordingState == AudioRecord.RECORDSTATE_RECORDING
  }

  private fun release() {
    synchronized(recorder) {
      isOver = true
      recorder.release()
    }
    audio.abandonAudioFocusRequest(quiet)
    pieces.close()
  }

  /** The next piece, or null once it is over and all was taken. */
  suspend fun next(): ByteArray? = pieces.receiveCatching().getOrNull()

  fun close() {
    synchronized(recorder) {
      if (isOver) return
      isOver = true
      // Whoever reads it is answered at once.
      runCatching { recorder.stop() }
    }
  }

  private fun onFocus(change: Int) {
    // A notification's sound is over at once, and asks only for quiet.
    if (change == AudioManager.AUDIOFOCUS_LOSS || change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) close()
  }

  private fun hear() {
    val piece = ByteArray(PIECE)
    var filled = 0
    var isTaken = true
    while (isTaken) {
      val read = recorder.read(piece, filled, PIECE - filled)
      if (read > 0) filled += read
      if (filled == PIECE || (read <= 0 && filled > 0)) {
        isTaken = pieces.trySend(piece.copyOf(filled)).isSuccess
        filled = 0
      }
      // It was stopped, by the app or by the system.
      if (read <= 0) break
    }
    close()
    release()
  }

  // The app asks for it before it opens this, and one that is refused is not initialized.
  @SuppressLint("MissingPermission")
  private fun open(): AudioRecord {
    val least = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
    val opened = try {
      AudioRecord(
        MediaRecorder.AudioSource.VOICE_RECOGNITION,
        RATE,
        AudioFormat.CHANNEL_IN_MONO,
        AudioFormat.ENCODING_PCM_16BIT,
        maxOf(least, BYTES_A_SECOND)
      )
    } catch (_: RuntimeException) {
      throw NotOpened()
    }
    if (opened.state == AudioRecord.STATE_INITIALIZED) return opened
    opened.release()
    throw NotOpened()
  }
}
