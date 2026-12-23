package dev.floti.pictures

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorSpace
import android.graphics.ImageDecoder
import android.graphics.Matrix
import android.media.ExifInterface
import android.os.Build
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt

/** The most of a picture that is decoded: its sides, and all its pixels together. Its shape stays. */
class Most(private val width: Int, private val height: Int, private val pixels: Int = Int.MAX_VALUE) {
  fun scale(width: Int, height: Int): Double =
    minOf(
      1.0,
      this.width / width.toDouble(),
      this.height / height.toDouble(),
      sqrt(pixels / (width.toDouble() * height))
    )
}

class Decoded(val bitmap: Bitmap, val type: String)

/** The picture in `bytes`, the right way up and no larger than `most`. The first of one that moves. */
fun decode(bytes: ByteArray, most: Most): Decoded =
  if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) decodeNow(bytes, most) else decodeBefore(bytes, most)

@androidx.annotation.RequiresApi(Build.VERSION_CODES.P)
private fun decodeNow(bytes: ByteArray, most: Most): Decoded {
  var type = ""
  val bitmap = ImageDecoder.decodeBitmap(ImageDecoder.createSource(ByteBuffer.wrap(bytes))) { decoder, info, _ ->
    type = info.mimeType
    val (width, height) = info.size.run { width to height }
    val scale = most.scale(width, height)
    if (scale < 1) decoder.setTargetSize(scaled(width, scale), scaled(height, scale))
    // It is read again to be written anew, and one in the graphics memory cannot be.
    decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
    decoder.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB))
  }
  return Decoded(bitmap, type)
}

/** Android 7 and 8, which do not turn a picture by themselves. */
@Suppress("DEPRECATION")
private fun decodeBefore(bytes: ByteArray, most: Most): Decoded {
  val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
  BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
  if (options.outWidth <= 0 || options.outHeight <= 0) throw IllegalArgumentException("not a picture")
  val turned = turnOf(bytes)
  val scale = if (turned.sideways) most.scale(options.outHeight, options.outWidth) else most.scale(options.outWidth, options.outHeight)
  options.inJustDecodeBounds = false
  options.inSampleSize = Integer.highestOneBit(max(1, (1 / scale).toInt()))
  val read = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options) ?: throw IllegalArgumentException("not a picture")
  val rest = min(1.0, scale * options.inSampleSize).toFloat()
  turned.matrix.postScale(rest, rest)
  val bitmap = Bitmap.createBitmap(read, 0, 0, read.width, read.height, turned.matrix, true)
  return Decoded(bitmap, options.outMimeType ?: "")
}

private class Turn(val matrix: Matrix, val sideways: Boolean)

private fun turnOf(bytes: ByteArray): Turn {
  val said = runCatching {
    ExifInterface(bytes.inputStream()).getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)
  }.getOrDefault(ExifInterface.ORIENTATION_NORMAL)
  val matrix = Matrix()
  when (said) {
    ExifInterface.ORIENTATION_FLIP_HORIZONTAL -> matrix.setScale(-1f, 1f)
    ExifInterface.ORIENTATION_ROTATE_180 -> matrix.setRotate(180f)
    ExifInterface.ORIENTATION_FLIP_VERTICAL -> matrix.setScale(1f, -1f)
    ExifInterface.ORIENTATION_TRANSPOSE -> matrix.apply { setRotate(90f); postScale(-1f, 1f) }
    ExifInterface.ORIENTATION_ROTATE_90 -> matrix.setRotate(90f)
    ExifInterface.ORIENTATION_TRANSVERSE -> matrix.apply { setRotate(-90f); postScale(-1f, 1f) }
    ExifInterface.ORIENTATION_ROTATE_270 -> matrix.setRotate(-90f)
  }
  return Turn(matrix, said >= ExifInterface.ORIENTATION_TRANSPOSE)
}

private fun scaled(side: Int, scale: Double) = max(1, (side * scale).roundToInt())

/** A PNG larger than this is a photo by its content, and goes as a JPEG. */
private const val MOST_PNG = 3 * 1024 * 1024
private const val QUALITY = 88

/**
 * `decoded` written anew, from its pixels alone: nothing the file said beside
 * them, such as where it was taken, is in it. What was sharp stays a PNG.
 */
fun encode(decoded: Decoded): Pair<ByteArray, String> {
  val bitmap = decoded.bitmap
  // What makes it brighter on some screens is a second picture with words of its own.
  if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) bitmap.gainmap = null
  if (decoded.type in SHARP) {
    val png = written(bitmap, Bitmap.CompressFormat.PNG)
    if (png.size <= MOST_PNG) return png to "image/png"
  }
  return written(onWhite(bitmap), Bitmap.CompressFormat.JPEG) to "image/jpeg"
}

private val SHARP = setOf("image/png", "image/gif", "image/webp")

private fun written(bitmap: Bitmap, format: Bitmap.CompressFormat): ByteArray =
  ByteArrayOutputStream().also { check(bitmap.compress(format, QUALITY, it)) { "not written" } }.toByteArray()

/** A JPEG has nothing to see through, and would have black there. */
private fun onWhite(bitmap: Bitmap): Bitmap {
  if (!bitmap.hasAlpha()) return bitmap
  return Bitmap.createBitmap(bitmap.width, bitmap.height, Bitmap.Config.ARGB_8888).also {
    Canvas(it).apply {
      drawColor(Color.WHITE)
      drawBitmap(bitmap, 0f, 0f, null)
    }
  }
}
