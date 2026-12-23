package dev.floti.pictures

import android.content.ActivityNotFoundException
import android.content.ClipboardManager
import android.content.Context
import android.net.Uri
import expo.modules.kotlin.activityresult.AppContextActivityResultLauncher
import expo.modules.kotlin.exception.CodedException
import expo.modules.kotlin.exception.Exceptions
import expo.modules.kotlin.functions.Coroutine
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private class NotRead : CodedException("ERR_PICTURE", "The picture could not be read", null)
private class NoCamera : CodedException("ERR_CAMERA", "The phone has no camera app", null)

/** The most read of a file the user chose. */
private const val MOST_READ = 100 * 1024 * 1024

class PicturesModule : Module() {
  private val context get() = appContext.reactContext ?: throw Exceptions.ReactContextLost()
  private val camera get() = Camera(context)
  private val clipboard get() = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
  private lateinit var photos: AppContextActivityResultLauncher<Int, List<Uri>>
  private lateinit var taking: AppContextActivityResultLauncher<String, Boolean>

  override fun definition() = ModuleDefinition {
    Name("FlotiPictures")

    OnCreate { appContext.reactContext?.let { Camera(it).clear() } }

    Class(Picture::class) {
      Property("width") { picture: Picture -> picture.ref.width }
      Property("height") { picture: Picture -> picture.ref.height }
    }

    RegisterActivityContracts {
      photos = registerForActivityResult(ChoosePhotos())
      taking = registerForActivityResult(TakePicture())
    }

    AsyncFunction("decode") Coroutine { bytes: ByteArray, width: Int, height: Int, pixels: Int ->
      Picture(reading { decode(bytes, Most(width, height, pixels)) }.bitmap, appContext)
    }

    AsyncFunction("prepare") Coroutine { address: String, longest: Int ->
      val uri = Uri.parse(address)
      val (body, type) = try {
        reading { encode(decode(bytesAt(uri), Most(longest, longest))) }
      } finally {
        camera.discard(uri)
      }
      mapOf("body" to body, "type" to type)
    }

    AsyncFunction("discard") { address: String -> camera.discard(Uri.parse(address)) }

    AsyncFunction("choose") Coroutine { most: Int -> photos.launch(most).map(Uri::toString) }

    AsyncFunction("take") Coroutine { ->
      val uri = camera.begin()
      val taken = try {
        taking.launch(uri.toString())
      } catch (_: ActivityNotFoundException) {
        throw NoCamera()
      }
      if (!taken) camera.discard(uri)
      uri.toString().takeIf { taken }
    }

    // What it is said to hold tells nobody: Android names an app that reads the rest.
    Function("canPaste") { clipboard.primaryClipDescription?.hasMimeType("image/*") == true }

    AsyncFunction("pasted") {
      clipboard.primaryClip?.run { (0 until itemCount).mapNotNull { getItemAt(it).uri?.toString() } } ?: emptyList<String>()
    }

    View(PictureView::class) {
      Prop("picture") { view: PictureView, picture: Picture? -> view.show(picture) }
      Prop("fills") { view: PictureView, fills: Boolean -> view.fill(fills) }
    }
  }

  /** Off the threads the app is drawn on. Why it failed is not said: it may name the file. */
  private suspend fun <T> reading(read: () -> T): T =
    withContext(Dispatchers.IO) {
      try {
        read()
      } catch (_: Exception) {
        throw NotRead()
      } catch (_: OutOfMemoryError) {
        throw NotRead()
      }
    }

  private fun bytesAt(uri: Uri): ByteArray {
    // Another app may hand over an address, and only what one lends is a picture of the user's choosing.
    require(uri.scheme == "content")
    val read = ByteArrayOutputStream()
    val buffer = ByteArray(64 * 1024)
    requireNotNull(context.contentResolver.openInputStream(uri)).use { from ->
      while (true) {
        val count = from.read(buffer)
        if (count < 0) return read.toByteArray()
        read.write(buffer, 0, count)
        require(read.size() <= MOST_READ)
      }
    }
  }
}
