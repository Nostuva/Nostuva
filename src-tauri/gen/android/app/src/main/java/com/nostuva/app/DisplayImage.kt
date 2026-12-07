package com.nostuva.app

import android.graphics.Bitmap
import android.graphics.ColorSpace
import android.graphics.ImageDecoder
import android.os.Build
import java.nio.ByteBuffer
import java.nio.ByteOrder

object DisplayImage {
  private const val HEADER_BYTES = 8
  private const val MAX_PIXELS = 64L * 1000 * 1000

  @Volatile
  private var failure: String? = null

  @JvmStatic
  fun lastError(): String? = failure

  @JvmStatic
  fun decode(bytes: ByteArray): ByteBuffer? {
    failure = null
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) {
      failure = "ImageDecoder needs Android 9 or newer"
      return null
    }
    return try {
      val source = ImageDecoder.createSource(ByteBuffer.wrap(bytes))
      val decoded = ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
        if (info.size.width.toLong() * info.size.height > MAX_PIXELS) {
          throw IllegalStateException("The image is larger than 64 megapixels")
        }
        decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        decoder.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB))
      }
      val bitmap = if (decoded.config == Bitmap.Config.ARGB_8888) {
        decoded
      } else {
        decoded.copy(Bitmap.Config.ARGB_8888, false).also { decoded.recycle() }
      }
      pack(bitmap)
    } catch (error: Throwable) {
      failure = error.message ?: error.javaClass.simpleName
      null
    }
  }

  private fun pack(bitmap: Bitmap): ByteBuffer {
    val buffer = ByteBuffer.allocateDirect(HEADER_BYTES + bitmap.byteCount)
      .order(ByteOrder.nativeOrder())
    buffer.putInt(bitmap.width)
    buffer.putInt(bitmap.height)
    bitmap.copyPixelsToBuffer(buffer)
    bitmap.recycle()
    return buffer
  }
}
