package com.nostuva.app

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.pm.PackageManager
import android.media.MediaRecorder
import android.os.Build
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import androidx.core.content.ContextCompat

object VoiceRecorder {
  private const val PERMISSION_REQUEST_CODE = 4127
  private const val SAMPLE_RATE = 48_000
  private const val BIT_RATE = 64_000

  private var recorder: MediaRecorder? = null
  private var bankedMs = 0L
  private var segmentStartedAt = 0L
  private var paused = false

  @Volatile private var permissionOutcome = 0

  @JvmStatic
  fun hasPermission(context: Context): Boolean =
    ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) ==
      PackageManager.PERMISSION_GRANTED

  @JvmStatic
  fun requestPermission(activity: Activity) {
    permissionOutcome = 0
    activity.runOnUiThread {
      PermissionPrompt.request(
        activity,
        arrayOf(Manifest.permission.RECORD_AUDIO),
        PERMISSION_REQUEST_CODE,
      )
    }
  }

  @JvmStatic
  fun permissionOutcome(): Int = permissionOutcome

  @JvmStatic
  fun onPermissionResult(requestCode: Int, grantResults: IntArray) {
    if (requestCode != PERMISSION_REQUEST_CODE) return
    permissionOutcome =
      if (grantResults.isNotEmpty() && grantResults[0] == PackageManager.PERMISSION_GRANTED) 1 else 2
  }

  @JvmStatic
  @Synchronized
  fun start(context: Context, path: String): String? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
      return "Voice notes need Android 10 or newer."
    }
    if (recorder != null) return "A recording session is already active"
    val next = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      MediaRecorder(context)
    } else {
      @Suppress("DEPRECATION") MediaRecorder()
    }
    return try {
      next.setAudioSource(MediaRecorder.AudioSource.MIC)
      next.setOutputFormat(MediaRecorder.OutputFormat.OGG)
      next.setAudioEncoder(MediaRecorder.AudioEncoder.OPUS)
      next.setAudioChannels(1)
      next.setAudioSamplingRate(SAMPLE_RATE)
      next.setAudioEncodingBitRate(BIT_RATE)
      next.setOutputFile(path)
      next.prepare()
      next.start()
      recorder = next
      bankedMs = 0L
      segmentStartedAt = SystemClock.elapsedRealtime()
      paused = false
      null
    } catch (e: Exception) {
      next.release()
      e.message ?: "Could not start the microphone"
    }
  }

  @JvmStatic
  @Synchronized
  fun startToPipe(context: Context): Int {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return -1
    if (recorder != null) return -1
    val next = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      MediaRecorder(context)
    } else {
      @Suppress("DEPRECATION") MediaRecorder()
    }
    val (readSide, writeSide) = ParcelFileDescriptor.createPipe()
    return try {
      next.setAudioSource(MediaRecorder.AudioSource.MIC)
      next.setOutputFormat(MediaRecorder.OutputFormat.OGG)
      next.setAudioEncoder(MediaRecorder.AudioEncoder.OPUS)
      next.setAudioChannels(1)
      next.setAudioSamplingRate(SAMPLE_RATE)
      next.setAudioEncodingBitRate(BIT_RATE)
      next.setOutputFile(writeSide.fileDescriptor)
      next.prepare()
      next.start()
      // MediaRecorder keeps its own duplicate; ours must close or the reader never sees the end.
      writeSide.close()
      recorder = next
      bankedMs = 0L
      segmentStartedAt = SystemClock.elapsedRealtime()
      paused = false
      readSide.detachFd()
    } catch (e: Exception) {
      next.release()
      writeSide.close()
      readSide.close()
      -1
    }
  }

  @JvmStatic
  @Synchronized
  fun pause(): String? {
    val active = recorder ?: return "No active recording session"
    if (paused) return null
    return try {
      active.pause()
      bankedMs += SystemClock.elapsedRealtime() - segmentStartedAt
      paused = true
      null
    } catch (e: Exception) {
      e.message ?: "Could not pause the recording"
    }
  }

  @JvmStatic
  @Synchronized
  fun resume(): String? {
    val active = recorder ?: return "No active recording session"
    if (!paused) return null
    return try {
      active.resume()
      segmentStartedAt = SystemClock.elapsedRealtime()
      paused = false
      null
    } catch (e: Exception) {
      e.message ?: "Could not resume the recording"
    }
  }

  @JvmStatic
  @Synchronized
  fun peak(): Int = if (paused) 0 else recorder?.maxAmplitude ?: 0

  @JvmStatic
  @Synchronized
  fun elapsedMs(): Long =
    if (recorder != null && !paused) {
      bankedMs + SystemClock.elapsedRealtime() - segmentStartedAt
    } else {
      bankedMs
    }

  @JvmStatic
  @Synchronized
  fun stop(): String? {
    val active = recorder ?: return "No active recording session"
    if (!paused) bankedMs += SystemClock.elapsedRealtime() - segmentStartedAt
    paused = true
    recorder = null
    return try {
      active.stop()
      null
    } catch (e: Exception) {
      "The recording was too short to save"
    } finally {
      active.release()
    }
  }

  @JvmStatic
  @Synchronized
  fun cancel() {
    val active = recorder ?: return
    recorder = null
    try {
      active.stop()
    } catch (_: Exception) {
    } finally {
      active.release()
    }
  }
}
