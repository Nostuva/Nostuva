package com.nostuva.app;

import android.database.Cursor;
import android.database.MatrixCursor;
import android.os.CancellationSignal;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract.Document;
import android.provider.DocumentsContract.Root;
import android.provider.DocumentsProvider;
import java.io.File;
import java.io.InputStream;
import java.io.FileOutputStream;
import java.io.IOException;

public class ZeroSizeDocumentsProvider extends DocumentsProvider {
  @Override public boolean onCreate() { return true; }

  @Override public Cursor queryRoots(String[] projection) {
    MatrixCursor cursor = new MatrixCursor(projection != null ? projection : new String[] {Root.COLUMN_ROOT_ID, Root.COLUMN_TITLE, Root.COLUMN_DOCUMENT_ID, Root.COLUMN_FLAGS, Root.COLUMN_ICON});
    cursor.newRow().add(Root.COLUMN_ROOT_ID, "zero-size-provider").add(Root.COLUMN_TITLE, "Zero-size provider").add(Root.COLUMN_DOCUMENT_ID, "root").add(Root.COLUMN_FLAGS, Root.FLAG_LOCAL_ONLY).add(Root.COLUMN_ICON, android.R.drawable.ic_menu_save);
    return cursor;
  }

  @Override public Cursor queryDocument(String id, String[] projection) {
    MatrixCursor cursor = documents(projection);
    addDocument(cursor, id);
    return cursor;
  }

  @Override public Cursor queryChildDocuments(String id, String[] projection, String sortOrder) {
    MatrixCursor cursor = documents(projection);
    addDocument(cursor, "zero-size");
    addDocument(cursor, "empty");
    return cursor;
  }

  private MatrixCursor documents(String[] projection) {
    return new MatrixCursor(projection != null ? projection : new String[] {Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE, Document.COLUMN_SIZE, Document.COLUMN_FLAGS});
  }

  private void addDocument(MatrixCursor cursor, String id) {
    String name = id.equals("root") ? "Fixtures" : id.equals("empty") ? "actually-empty.pdf" : "provider-size-zero.pdf";
    cursor.newRow().add(Document.COLUMN_DOCUMENT_ID, id).add(Document.COLUMN_DISPLAY_NAME, name).add(Document.COLUMN_MIME_TYPE, id.equals("root") ? Document.MIME_TYPE_DIR : "application/pdf").add(Document.COLUMN_SIZE, 0).add(Document.COLUMN_FLAGS, 0);
  }

  @Override public ParcelFileDescriptor openDocument(String id, String mode, CancellationSignal signal) throws java.io.FileNotFoundException {
    if (!mode.equals("r") || id.equals("root")) throw new java.io.FileNotFoundException(id);
    File file = new File(getContext().getCacheDir(), id + ".pdf");
    try {
      if (!file.exists()) {
        if (id.equals("empty")) file.createNewFile();
        else try (InputStream source = getContext().getAssets().open("provider-document.pdf"); FileOutputStream output = new FileOutputStream(file)) {
          byte[] buffer = new byte[4096];
          int count;
          while ((count = source.read(buffer)) != -1) output.write(buffer, 0, count);
        }
      }
      return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
    } catch (IOException error) {
      throw new java.io.FileNotFoundException(error.toString());
    }
  }
}
