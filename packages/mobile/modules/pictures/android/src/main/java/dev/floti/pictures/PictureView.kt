package dev.floti.pictures

import android.content.Context
import android.graphics.Bitmap
import android.widget.ImageView
import expo.modules.kotlin.AppContext
import expo.modules.kotlin.sharedobjects.SharedRef
import expo.modules.kotlin.views.ExpoView

/** A decoded picture, which JavaScript holds and lets go. */
class Picture(bitmap: Bitmap, appContext: AppContext) : SharedRef<Bitmap>(bitmap, appContext) {
  override val nativeRefType = "image"

  /** A view may still be about to draw it: it is let go once the views have what took its place. */
  override val releasesAfterPendingViewUpdates = true

  /** So that what holds it is cleared away as soon as what it holds would ask for. */
  override fun getAdditionalMemoryPressure() = ref.allocationByteCount
}

class PictureView(context: Context, appContext: AppContext) : ExpoView(context, appContext) {
  private val image = ImageView(context)

  init {
    addView(image, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
  }

  fun show(picture: Picture?) = image.setImageBitmap(picture?.ref)

  fun fill(fills: Boolean) {
    image.scaleType = if (fills) ImageView.ScaleType.CENTER_CROP else ImageView.ScaleType.FIT_CENTER
  }
}
