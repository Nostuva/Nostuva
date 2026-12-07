package com.nostuva.app

import android.app.Activity
import android.webkit.JavascriptInterface
import androidx.core.app.ActivityCompat

object PermissionPrompt {
  @Volatile private var open = false

  fun request(activity: Activity, permissions: Array<String>, requestCode: Int) {
    open = true
    ActivityCompat.requestPermissions(activity, permissions, requestCode)
  }

  fun answered() {
    open = false
  }

  @JavascriptInterface
  fun prompting(): Boolean = open
}
