package dev.floti.pictures

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.MediaStore
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts.PickMultipleVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia
import androidx.activity.result.contract.ActivityResultContracts.PickVisualMedia.ImageOnly
import androidx.core.content.FileProvider
import expo.modules.kotlin.activityresult.AppContextActivityResultContract
import java.io.File
import java.util.UUID

/** Lends the camera's app the one file it writes its picture to. */
class CameraFiles : FileProvider()

/** The pictures the camera's app wrote. Each has the place and the camera in it, so none outlives being read. */
class Camera(private val context: Context) {
  private val folder get() = File(context.cacheDir, "camera")
  private val authority get() = "${context.packageName}.camera"

  /** Deletes what an app that was ended left behind. */
  fun clear() {
    folder.deleteRecursively()
  }

  /** A new file for one picture. */
  fun begin(): Uri {
    folder.mkdirs()
    return FileProvider.getUriForFile(context, authority, File(folder, "${UUID.randomUUID()}.jpg"))
  }

  /** Deletes the picture at `uri`, where it is one of these. */
  fun discard(uri: Uri) {
    if (uri.authority == authority) context.contentResolver.delete(uri, null, null)
  }
}

/** The camera's own app, which writes one picture to the file it is given. Android wants the camera permission of this one too, as the app declares it. */
class TakePicture : AppContextActivityResultContract<String, Boolean> {
  override fun createIntent(context: Context, input: String): Intent =
    Intent(MediaStore.ACTION_IMAGE_CAPTURE)
      .putExtra(MediaStore.EXTRA_OUTPUT, Uri.parse(input))
      .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION)

  override fun parseResult(input: String, resultCode: Int, intent: Intent?) = resultCode == Activity.RESULT_OK
}

/** The system's photo picker, which hands over what the user chose and nothing else. */
class ChoosePhotos : AppContextActivityResultContract<Int, List<Uri>> {
  override fun createIntent(context: Context, input: Int): Intent =
    PickVisualMediaRequest(ImageOnly).let {
      // The one for many refuses to be asked for one.
      if (input > 1) PickMultipleVisualMedia(input).createIntent(context, it) else PickVisualMedia().createIntent(context, it)
    }

  override fun parseResult(input: Int, resultCode: Int, intent: Intent?): List<Uri> =
    if (input > 1) {
      PickMultipleVisualMedia(input).parseResult(resultCode, intent)
    } else {
      listOfNotNull(PickVisualMedia().parseResult(resultCode, intent))
    }
}
