package com.nostuva.app

import android.app.Activity
import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.provider.OpenableColumns
import android.provider.DocumentsContract
import android.util.Log
import android.webkit.JavascriptInterface
import org.json.JSONArray
import org.json.JSONObject
import java.io.Closeable
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong

object DocumentFiles {
  private data class Lease(val owner: Closeable, val writer: ParcelFileDescriptor?)
  private val nextToken = AtomicLong()
  private val leases = ConcurrentHashMap<Long, Lease>()

  @JvmStatic
  fun open(context: Context, uriText: String, writing: Boolean): String {
    val uri = Uri.parse(uriText)
    return try {
      require(uri.scheme == "content") { "The selected document URI is invalid" }
      val descriptor: ParcelFileDescriptor
      val owner: Closeable
      val offset: Long
      val length: Long
      if (writing) {
        descriptor = requireNotNull(context.contentResolver.openFileDescriptor(uri, "wt"))
        owner = descriptor
        offset = 0
        length = -1
      } else {
        val asset = requireNotNull(context.contentResolver.openAssetFileDescriptor(uri, "r"))
        descriptor = asset.parcelFileDescriptor
        owner = asset
        offset = asset.startOffset
        length = asset.declaredLength
      }
      retain(owner, descriptor, offset, length, writing)

    } catch (error: Throwable) {
      Log.e("NostuvaDocuments", "Document open failed writing=$writing (${error.javaClass.simpleName})")
      JSONObject().put("error", "Couldn't open the selected document: ${error.message}").toString()
    }
  }

  @JvmStatic
  fun retain(owner: Closeable, descriptor: ParcelFileDescriptor, offset: Long, length: Long, writing: Boolean): String {
    try {
      // The provider's close callback must observe the finished file.
      val duplicate = ParcelFileDescriptor.dup(descriptor.fileDescriptor).detachFd()
      val token = nextToken.incrementAndGet()
      leases[token] = Lease(owner, if (writing) descriptor else null)
      return JSONObject().put("fd", duplicate).put("token", token)
        .put("offset", offset).put("length", length).toString()
    } catch (error: Throwable) {
      owner.close()
      throw error
    }
  }

  @JvmStatic
  fun finish(token: Long, successful: Boolean): String? {
    val lease = leases.remove(token) ?: return null
    return runCatching {
      if (!successful && lease.writer != null) lease.writer.closeWithError("The export did not finish")
      else lease.owner.close()
    }.exceptionOrNull()?.let {
      Log.e("NostuvaDocuments", "Document close failed (${it.javaClass.simpleName})")
      "Couldn't finish the document"
    }
  }

  @JvmStatic
  fun createExport(context: Context, treeText: String, name: String, mime: String): String {
    return runCatching {
      val tree = Uri.parse(treeText)
      require(tree.scheme == "content" && DocumentsContract.isTreeUri(tree) && validExportName(name))
      val resolver = context.contentResolver
      val parentId = DocumentsContract.getTreeDocumentId(tree)
      val parent = DocumentsContract.buildDocumentUriUsingTree(tree, parentId)
      val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, parentId)
      val idColumn = DocumentsContract.Document.COLUMN_DOCUMENT_ID
      val nameColumn = DocumentsContract.Document.COLUMN_DISPLAY_NAME
      val flagsColumn = DocumentsContract.Document.COLUMN_FLAGS
      val existingIds = mutableSetOf<String>()
      requireNotNull(resolver.query(children, arrayOf(idColumn, nameColumn), null, null, null)).use { rows ->
        check(!rows.extras.getBoolean(DocumentsContract.EXTRA_LOADING))
        while (rows.moveToNext()) {
          val id = requireNotNull(rows.getString(0))
          val existingName = requireNotNull(rows.getString(1))
          if (existingName.equals(name, ignoreCase = true)) {
            return JSONObject().put("exists", true).toString()
          }
          existingIds.add(id)
        }
      }

      val created = requireNotNull(DocumentsContract.createDocument(resolver, parent, mime, name))
      check(created.authority == tree.authority)
      val createdId = DocumentsContract.getDocumentId(created)
      if (createdId == parentId || createdId in existingIds) {
        return JSONObject().put("exists", true).toString()
      }
      val target = DocumentsContract.buildDocumentUriUsingTree(tree, createdId)
      try {
        val matches = requireNotNull(resolver.query(target, arrayOf(nameColumn, flagsColumn), null, null, null)).use { row ->
          check(row.moveToFirst())
          check(row.getInt(1) and DocumentsContract.Document.FLAG_SUPPORTS_DELETE != 0)
          row.getString(0) == name
        }
        if (!matches) {
          removeUnfinishedExport(context, target)
          return JSONObject().put("exists", true).toString()
        }
        JSONObject().put("uri", target.toString()).toString()
      } catch (error: Exception) {
        removeUnfinishedExport(context, target)
        throw error
      }
    }.getOrElse {
      JSONObject().put("error", "Couldn't create the document").toString()
    }
  }

  fun validExportName(name: String): Boolean =
    name.isNotBlank() && name != "." && name != ".." &&
      name.none { it == '/' || it == '\\' || it.isISOControl() }

  private fun removeUnfinishedExport(context: Context, uri: Uri) {
    if (!deleteCreated(context, uri.toString())) {
      Log.w("NostuvaDocuments", "Could not remove an unfinished export document")
    }
  }

  @JvmStatic
  fun deleteCreated(context: Context, uriText: String): Boolean {
    val uri = Uri.parse(uriText)
    return uri.scheme == "content" && runCatching {
      DocumentsContract.deleteDocument(context.contentResolver, uri)
    }.getOrDefault(false)
  }
}

class OwnedDocumentPicker(
  private val activity: Activity,
  private val background: () -> Unit,
) {
  private class Request(val code: Int) {
    var interrupted = false
  }

  private val main = Handler(Looper.getMainLooper())
  private var request: Request? = null
  private var finishedBeforeFocus = false
  @Volatile private var active = false
  @Volatile private var naming = false

  fun isActive(): Boolean = active || naming

  fun starting(intent: Intent, code: Int, sealedSpaceOpen: Boolean) {
    if (!sealedSpaceOpen || code < 0) return
    val opens = intent.action == Intent.ACTION_OPEN_DOCUMENT ||
      intent.action == Intent.ACTION_GET_CONTENT ||
      intent.action == Intent.ACTION_OPEN_DOCUMENT_TREE
    if (!opens) return
    request = Request(code)
    finishedBeforeFocus = false
    active = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S_V2 && !activity.isInMultiWindowMode
  }

  fun launchFailed(code: Int) {
    if (request?.code != code) return
    request = null
    active = false
  }

  fun stopped() {
    if (finishedBeforeFocus || naming) {
      finishedBeforeFocus = false
      background()
      return
    }
    val current = request ?: return
    if (active) main.postDelayed({ checkForeground(current) }, 120)
  }

  fun resumed() {
    active = false
  }

  fun focused() {
    finishedBeforeFocus = false
  }

  fun naming(showing: Boolean) {
    naming = showing
    if (!showing) finishedBeforeFocus = true
  }

  private fun checkForeground(current: Request) {
    if (request !== current || !active) return
    val visible = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S_V2 &&
      !activity.isInMultiWindowMode && runCatching {
        val manager = activity.getSystemService(ActivityManager::class.java)
        val power = activity.getSystemService(PowerManager::class.java)
        power?.isInteractive == true && manager?.appTasks?.any { task ->
          val info = task.taskInfo ?: return@any false
          info.taskId == activity.taskId && info.isVisible
        } == true
      }.getOrDefault(false)
    if (visible) {
      main.postDelayed({ checkForeground(current) }, 120)
      return
    }
    current.interrupted = true
    active = false
    background()
  }

  fun acceptResult(code: Int): Boolean {
    val current = request?.takeIf { it.code == code } ?: return true
    request = null
    active = false
    finishedBeforeFocus = !current.interrupted
    return !current.interrupted
  }
}

class PickedDocuments(
  private val context: Context,
  private val picker: OwnedDocumentPicker,
) {
  @Volatile private var waiting = false
  @Volatile private var selected = "[]"

  @JavascriptInterface
  fun pickerActive(): Boolean = picker.isActive()

  @JavascriptInterface
  fun beginPick() {
    selected = "[]"
    waiting = true
  }

  fun receive(resultCode: Int, data: Intent?) {
    if (!waiting) return
    waiting = false
    if (resultCode != Activity.RESULT_OK) {
      selected = "[]"
      return
    }
    val uris = data?.clipData?.let { clip -> (0 until clip.itemCount).map { clip.getItemAt(it).uri } }
      ?: listOfNotNull(data?.data)
    val result = JSONArray()
    for (uri in uris) {
      val document = JSONObject().put("uri", uri.toString())
      try {
        document.put("isDocument", DocumentsContract.isDocumentUri(context, uri))
        document.put("mimeType", context.contentResolver.getType(uri))
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { cursor ->
          if (cursor.moveToFirst()) {
            document.put("name", cursor.getString(0))
            document.put("size", if (cursor.isNull(1)) JSONObject.NULL else cursor.getLong(1))
          }
        }
      } catch (error: Throwable) {
        Log.w("NostuvaDocuments", "Document metadata unavailable (${error.javaClass.simpleName})")
      }
      result.put(document)
    }
    selected = result.toString()
  }

  @JavascriptInterface
  fun consumePick(): String {
    val result = selected
    selected = "[]"
    return result
  }
}
