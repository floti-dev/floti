package dev.floti.pluginpage

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffColorFilter
import android.graphics.RectF
import android.net.Uri
import android.util.Base64
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import com.caverock.androidsvg.SVG
import java.io.ByteArrayOutputStream

/** An adaptive icon's side in px at the highest density, and the part of it a glyph takes: a launcher cuts the rest. */
private const val ICON_PX = 432
private const val GLYPH_PX = 192

/** The most a plugin's icon may be before it is read, twice what a host gives. */
private const val ICON_CHARS = 1024 * 1024

/**
 * A plugin's icon, a PNG or an SVG in a `data:` address, `side` px square, or
 * null for one that cannot be drawn. Only its shape matters: what shows it
 * gives it its colour. An SVG's own references are not followed.
 */
internal fun glyph(address: String, side: Int): Bitmap? = runCatching {
  val (head, encoded) = address.also { require(it.length <= ICON_CHARS) }.split(',', limit = 2)
  val bytes = Base64.decode(encoded, Base64.DEFAULT)
  val drawn = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
  val canvas = Canvas(drawn)
  if (head.startsWith("data:image/svg+xml")) {
    SVG.setInternalEntitiesEnabled(false)
    val svg = SVG.getFromString(bytes.decodeToString())
    if (svg.documentViewBox == null) svg.setDocumentViewBox(0f, 0f, svg.documentWidth, svg.documentHeight)
    svg.setDocumentWidth("100%")
    svg.setDocumentHeight("100%")
    svg.renderToCanvas(canvas, RectF(0f, 0f, side.toFloat(), side.toFloat()))
  } else {
    val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, size)
    // Its size as drawn is not its size as sent.
    val shrink = Integer.highestOneBit(maxOf(1, maxOf(size.outWidth, size.outHeight) / side))
    val read = BitmapFactory.Options().apply { inSampleSize = shrink }
    val picture = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, read)
    val scale = side.toFloat() / maxOf(picture.width, picture.height)
    val (width, height) = picture.width * scale to picture.height * scale
    val (left, top) = (side - width) / 2 to (side - height) / 2
    canvas.drawBitmap(picture, null, RectF(left, top, left + width, top + height), Paint(Paint.FILTER_BITMAP_FLAG))
  }
  drawn
}.getOrNull()

internal fun asAddress(picture: Bitmap): String {
  val out = ByteArrayOutputStream()
  picture.compress(Bitmap.CompressFormat.PNG, 100, out)
  return "data:image/png;base64," + Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP)
}

/** Pages on the home screen. Each is known by the link it opens. */
internal class HomeScreen(private val context: Context) {
  val takes: Boolean get() = ShortcutManagerCompat.isRequestPinShortcutSupported(context)

  /** Asks the launcher, which asks the user. False when it asks nobody. */
  fun pin(link: String, label: String, icon: String?, color: Int, ground: Int): Boolean {
    val face = Bitmap.createBitmap(ICON_PX, ICON_PX, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(face)
    canvas.drawColor(ground)
    icon?.let { glyph(it, GLYPH_PX) }?.let {
      val inset = (ICON_PX - GLYPH_PX) / 2f
      canvas.drawBitmap(it, inset, inset, Paint().apply { colorFilter = PorterDuffColorFilter(color, PorterDuff.Mode.SRC_IN) })
    }
    // Only this app is given it, whatever else takes such a link.
    val opens = Intent(Intent.ACTION_VIEW, Uri.parse(link)).setPackage(context.packageName)
    val shortcut = ShortcutInfoCompat.Builder(context, link)
      .setShortLabel(label)
      .setIcon(IconCompat.createWithAdaptiveBitmap(face))
      .setIntent(opens)
      .build()
    // One that was turned off with its plugin is turned on with it.
    ShortcutManagerCompat.enableShortcuts(context, listOf(shortcut))
    return ShortcutManagerCompat.requestPinShortcut(context, shortcut, null)
  }

  fun pinned(): List<String> =
    ShortcutManagerCompat.getShortcuts(context, ShortcutManagerCompat.FLAG_MATCH_PINNED).filter { it.isEnabled }.map { it.id }

  /** An app cannot take a shortcut away. It opens nothing any more, and the launcher says `why`. */
  fun disable(links: List<String>, why: String) = ShortcutManagerCompat.disableShortcuts(context, links, why)
}
