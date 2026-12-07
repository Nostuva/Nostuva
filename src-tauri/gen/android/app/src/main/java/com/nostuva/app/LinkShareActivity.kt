package com.nostuva.app

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import android.util.Log
import android.widget.Toast

class LinkShareActivity : Activity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    saveShare(intent)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    saveShare(intent)
  }

  private fun saveShare(source: Intent) {
    try {
      val url = if (source.action == Intent.ACTION_SEND && source.type == "text/plain") {
        LinkShareInbox.extractUrl(source.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString())
      } else null
      val message = when {
        url == null -> "Share an http or https link to Nostuva"
        !LinkShareInbox.save(this, url) -> "Nostuva's link inbox is full. Open Nostuva, then share again"
        else -> null
      }
      if (message != null) Toast.makeText(this, message, Toast.LENGTH_LONG).show()
    } catch (error: Exception) {
      Log.e("NostuvaLinkShare", "Could not store the shared link", error)
      Toast.makeText(this, "Link could not be saved. Please share it again", Toast.LENGTH_LONG).show()
    } finally {
      finish()
    }
  }
}
