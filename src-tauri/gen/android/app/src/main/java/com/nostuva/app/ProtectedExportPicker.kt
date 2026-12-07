package com.nostuva.app

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.text.InputType
import android.widget.EditText
import android.widget.FrameLayout
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class ProtectedExportOptions {
  lateinit var suggestedName: String
}

@TauriPlugin
class ProtectedExportPicker(private val activity: Activity) : Plugin(activity) {
  @Command
  fun pick(invoke: Invoke) {
    activity.runOnUiThread {
      try {
        val folder = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(
          Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
        )
        startActivityForResult(invoke, folder, "folderPicked")
      } catch (_: Exception) {
        invoke.reject("Couldn't open the folder picker")
      }
    }
  }

  @ActivityCallback
  fun folderPicked(invoke: Invoke, result: ActivityResult) {
    val tree = result.data?.data
    if (result.resultCode != Activity.RESULT_OK || tree == null) {
      invoke.resolve(JSObject())
      return
    }
    val owner = activity as? MainActivity ?: run {
      invoke.resolve(JSObject())
      return
    }
    val suggested = invoke.parseArgs(ProtectedExportOptions::class.java).suggestedName
    val field = EditText(owner).apply {
      inputType = InputType.TYPE_CLASS_TEXT
      setSingleLine()
      setText(suggested)
      selectAll()
    }
    val content = FrameLayout(owner).apply {
      val inset = (24 * resources.displayMetrics.density).toInt()
      setPadding(inset, 0, inset, 0)
      addView(field)
    }
    val dialog = AlertDialog.Builder(owner)
      .setTitle("Save a copy")
      .setView(content)
      .setNegativeButton("Cancel") { _, _ -> invoke.resolve(JSObject()) }
      .setPositiveButton("Save", null)
      .setOnCancelListener { invoke.resolve(JSObject()) }
      .create()
    owner.showProtectedExportName(dialog)
    dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
      val name = field.text.toString().trim()
      if (!DocumentFiles.validExportName(name)) {
        field.error = "Enter a file name"
        return@setOnClickListener
      }
      dialog.dismiss()
      val location = JSObject().put("tree", tree.toString()).put("name", name)
      invoke.resolve(JSObject().put("location", location))
    }
  }
}
