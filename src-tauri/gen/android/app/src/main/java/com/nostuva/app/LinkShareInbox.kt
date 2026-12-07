package com.nostuva.app

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.URI
import java.util.UUID

object LinkShareInbox {
  const val CAPACITY = 128
  const val MAX_URL_BYTES = 8192
  private const val DATABASE = "link-share-inbox.sqlite"

  fun extractUrl(text: String?): String? {
    if (text == null || text.length > 32768) return null
    val urls = text.trim().split(Regex("\\s+")).filter { validUrl(it) }.distinct()
    return urls.singleOrNull()
  }

  private fun validUrl(url: String): Boolean {
    if (url.toByteArray(Charsets.UTF_8).size > MAX_URL_BYTES || url.any { it.isISOControl() }) return false
    return try {
      val parsed = URI(url)
      (parsed.scheme.equals("https", true) || parsed.scheme.equals("http", true)) &&
        !parsed.host.isNullOrEmpty() && parsed.rawUserInfo == null &&
        (parsed.port == -1 || parsed.port in 1..65535)
    } catch (_: Exception) { false }
  }

  private fun open(context: Context): SQLiteDatabase {
    val db = SQLiteDatabase.openOrCreateDatabase(File(context.filesDir, DATABASE), null)
    try {
      db.execSQL("PRAGMA synchronous = FULL")
      db.rawQuery("PRAGMA journal_mode = DELETE", null).use { it.moveToFirst() }
      db.rawQuery("PRAGMA max_page_count = 1024", null).use { it.moveToFirst() }
      db.execSQL("CREATE TABLE IF NOT EXISTS inbox (id TEXT PRIMARY KEY NOT NULL, url TEXT UNIQUE NOT NULL)")
      db.execSQL("CREATE TABLE IF NOT EXISTS failed (id TEXT PRIMARY KEY NOT NULL, url TEXT NOT NULL, reason TEXT NOT NULL)")
      return db
    } catch (error: Exception) {
      db.close()
      throw error
    }
  }

  fun save(context: Context, url: String): Boolean {
    require(validUrl(url))
    open(context).use { db ->
      db.beginTransaction()
      try {
        val duplicate = db.rawQuery("SELECT 1 FROM inbox WHERE url = ?", arrayOf(url)).use { it.moveToFirst() }
        val count = db.rawQuery("SELECT count(*) FROM inbox", null).use { it.moveToFirst(); it.getInt(0) }
        if (!duplicate && count >= CAPACITY) return false
        if (!duplicate) {
          val values = ContentValues().apply {
            put("id", UUID.randomUUID().toString())
            put("url", url)
          }
          db.insertOrThrow("inbox", null, values)
        }
        db.setTransactionSuccessful()
      } finally { db.endTransaction() }
    }
    return true
  }

  @JvmStatic
  fun pending(context: Context): String = open(context).use { db ->
    val entries = JSONArray()
    db.rawQuery("SELECT id, url FROM inbox ORDER BY rowid LIMIT $CAPACITY", null).use { cursor ->
      while (cursor.moveToNext()) entries.put(JSONObject().put("id", cursor.getString(0)).put("url", cursor.getString(1)))
    }
    entries.toString()
  }

  @JvmStatic
  fun acknowledge(context: Context, id: String) {
    open(context).use { db -> db.delete("inbox", "id = ?", arrayOf(id)) }
  }

  @JvmStatic
  fun reject(context: Context, id: String, reason: String) {
    open(context).use { db ->
      db.beginTransaction()
      try {
        db.execSQL("INSERT OR REPLACE INTO failed(id, url, reason) SELECT id, url, ? FROM inbox WHERE id = ?", arrayOf(reason.take(512), id))
        db.execSQL("DELETE FROM failed WHERE rowid NOT IN (SELECT rowid FROM failed ORDER BY rowid DESC LIMIT $CAPACITY)")
        db.delete("inbox", "id = ?", arrayOf(id))
        db.setTransactionSuccessful()
      } finally { db.endTransaction() }
    }
  }

  fun failed(context: Context): String = open(context).use { db ->
    val entries = JSONArray()
    db.rawQuery("SELECT id, url, reason FROM failed ORDER BY rowid", null).use { cursor ->
      while (cursor.moveToNext()) entries.put(JSONObject().put("id", cursor.getString(0)).put("url", cursor.getString(1)).put("reason", cursor.getString(2)))
    }
    entries.toString()
  }
}
