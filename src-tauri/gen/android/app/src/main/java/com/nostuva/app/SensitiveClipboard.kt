package com.nostuva.app

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle

// Copies a secret the way password managers do: hidden from the keyboard's clipboard preview
// (Android 13+) and cleared after a minute unless something else was copied since.
object SensitiveClipboard {
    private const val EXTRA_IS_SENSITIVE = "android.content.extra.IS_SENSITIVE"
    private const val CLEAR_AFTER_MS = 60_000L

    @JvmStatic
    fun copy(context: Context, text: String) {
        val appContext = context.applicationContext
        val main = Handler(Looper.getMainLooper())
        main.post {
            val manager = appContext.getSystemService(ClipboardManager::class.java) ?: return@post
            val clip = ClipData.newPlainText("Nostuva", text)
            clip.description.extras = PersistableBundle().apply {
                putBoolean(EXTRA_IS_SENSITIVE, true)
            }
            manager.setPrimaryClip(clip)
            main.postDelayed({ clearIfStill(manager, text) }, CLEAR_AFTER_MS)
        }
    }

    private fun clearIfStill(manager: ClipboardManager, text: String) {
        val current = try {
            manager.primaryClip?.getItemAt(0)?.text?.toString()
        } catch (_: SecurityException) {
            null
        }
        // A backgrounded app reads null (Android 10+): clear then too, as password managers do.
        if (current != null && current != text) return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            manager.clearPrimaryClip()
        } else {
            manager.setPrimaryClip(ClipData.newPlainText("", ""))
        }
    }
}
