package dev.floti.terminal

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Typeface
import android.util.Log
import androidx.core.content.res.ResourcesCompat
import java.nio.ByteBuffer
import java.util.BitSet

/**
 * The terminal's own font, which is in the app for its other text too
 * (`expo-font` in app.json), and which characters it has. The phone's fonts
 * draw the rest, one cell at a time, as theirs are not the width of a cell.
 *
 * Reading the font's table of characters is Okena's way (`third-party/okena.txt`):
 * the phone answers only whether any of its fonts has one.
 */
internal class Fonts private constructor(context: Context) {
  val regular: Typeface
  val bold: Typeface
  private val has: BitSet

  init {
    val own = load(context, "cascadia_mono_400regular")
    regular = own ?: Typeface.MONOSPACE
    bold = load(context, "cascadia_mono_700bold") ?: Typeface.create(regular, Typeface.BOLD)
    has = if (own == null) ASCII else characters(context, "cascadia_mono_400regular")
  }

  fun has(code: Int) = has[code]

  companion object {
    private const val TAG = "FlotiTerminal"
    private val ASCII = BitSet().apply { set(0x20, 0x7f) }

    @SuppressLint("StaticFieldLeak")
    private var made: Fonts? = null

    /** The one there is, made at the first call, on the main thread. */
    fun of(context: Context): Fonts = made ?: Fonts(context.applicationContext).also { made = it }

    // By name: the app's build makes the resource, which this module is built before.
    @SuppressLint("DiscouragedApi")
    private fun idOf(context: Context, name: String) = context.resources.getIdentifier(name, "font", context.packageName)

    private fun load(context: Context, name: String): Typeface? = try {
      ResourcesCompat.getFont(context, idOf(context, name))
    } catch (e: RuntimeException) {
      Log.w(TAG, "The app has no font $name", e)
      null
    }

    private fun characters(context: Context, name: String): BitSet = try {
      val bytes = context.resources.openRawResource(idOf(context, name)).use { it.readBytes() }
      charactersOf(ByteBuffer.wrap(bytes))
    } catch (e: Exception) {
      Log.w(TAG, "The characters of $name cannot be read", e)
      ASCII
    }

    /** What a TrueType font has a glyph for, by its `cmap` table of format 12. */
    fun charactersOf(font: ByteBuffer): BitSet {
      val found = BitSet()
      val table = (0 until font.getShort(4)).map { 12 + it * 16 }.firstOrNull { font.getInt(it) == CMAP } ?: return ASCII
      val cmap = font.getInt(table + 8)
      val groups = (0 until font.getShort(cmap + 2))
        .map { cmap + font.getInt(cmap + 4 + it * 8 + 4) }
        .firstOrNull { font.getShort(it).toInt() == 12 } ?: return ASCII
      for (group in 0 until font.getInt(groups + 12)) {
        val at = groups + 16 + group * 12
        found.set(font.getInt(at), font.getInt(at + 4) + 1)
      }
      return found
    }

    /** `cmap`, as the four letters are in the file. */
    private const val CMAP = 0x636d6170
  }
}
