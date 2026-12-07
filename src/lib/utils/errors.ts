import type { FileUploadErrorCode, FileUploadError } from "$types";

/**
 * Error handling and validation utilities for the application
 */

// Constants
export const MAX_FILE_SIZE = 50 * 1024 * 1024; // 50MB
export const MAX_FILE_SIZE_MB = 50;

export const ALLOWED_IMAGE_TYPES = [
  "image/jpeg",
  "image/png",
  "image/gif",
  "image/webp",
  "image/bmp",
  "image/svg+xml",
  "image/tiff",
  "image/heic",
  "image/heif",
  "image/avif",
] as const;

export const ALLOWED_VIDEO_TYPES = [
  "video/mp4",
  "video/webm",
  "video/quicktime",
  "video/x-msvideo",
] as const;

export const ALLOWED_AUDIO_TYPES = [
  "audio/mpeg",
  "audio/wav",
  "audio/ogg",
] as const;

export const ALLOWED_DOCUMENT_TYPES = [
  "application/pdf",
  "application/msword",
  "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
  "application/vnd.ms-excel",
  "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  "application/vnd.ms-powerpoint",
  "application/vnd.openxmlformats-officedocument.presentationml.presentation",
  "text/plain",
  "text/markdown",
  "application/json",
] as const;

export const ALL_ALLOWED_TYPES = [
  ...ALLOWED_IMAGE_TYPES,
  ...ALLOWED_VIDEO_TYPES,
  ...ALLOWED_AUDIO_TYPES,
  ...ALLOWED_DOCUMENT_TYPES,
] as const;

/**
 * Creates a standardized app error object
 */
export function createError(
  code: FileUploadErrorCode,
  message: string,
  details?: string,
): FileUploadError {
  return { code, message, details };
}

export function validateFile(file: File): FileUploadError | null {
  // Check file type (allow empty type for unknown files)
  const mimeType = file.type || "application/octet-stream";

  // We allow any file type and any file size for local-first storage
  // The backend will handle files appropriately

  return null;
}

export function validateFiles(files: File[]): {
  valid: File[];
  errors: Array<{ file: File; error: FileUploadError }>;
} {
  const valid: File[] = [];
  const errors: Array<{ file: File; error: FileUploadError }> = [];

  for (const file of files) {
    const error = validateFile(file);
    if (error) {
      errors.push({ file, error });
    } else {
      valid.push(file);
    }
  }

  return { valid, errors };
}

/**
 * Parses error from Tauri invoke calls
 */
export function parseInvokeError(error: unknown): FileUploadError {
  if (typeof error === "string") {
    // Rust errors come as strings
    if (error.includes("File too large")) {
      return createError("FILE_TOO_LARGE", "That file is too large", error);
    }
    if (error.includes("Failed to connect to database")) {
      return createError("DATABASE_ERROR", "Can't reach the database", error);
    }
    if (error.includes("Failed to write")) {
      return createError("UPLOAD_FAILED", "Couldn't save the file", error);
    }
    return createError("UPLOAD_FAILED", "Couldn't add the file", error);
  }

  if (error instanceof Error) {
    return createError("UNKNOWN_ERROR", error.message, error.stack);
  }

  return createError("UNKNOWN_ERROR", "Something went wrong", String(error));
}

/**
 * Formats an error for display to the user
 */
export function formatErrorMessage(error: FileUploadError): string {
  if (error.details) {
    return `${error.message}: ${error.details}`;
  }
  return error.message;
}

/**
 * Formats file size for display
 */
export function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024)
    return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return `${(bytes / 1024 / 1024 / 1024).toFixed(1)} GB`;
}

/**
 * Gets a human-readable file type description
 */
export function getFileTypeDescription(mimeType: string): string {
  if (mimeType.startsWith("image/")) return "Image";
  if (mimeType.startsWith("video/")) return "Video";
  if (mimeType.startsWith("audio/")) return "Audio";
  if (mimeType === "application/pdf") return "PDF";
  if (mimeType.includes("document") || mimeType.includes("word"))
    return "Document";
  if (mimeType.includes("spreadsheet") || mimeType.includes("excel"))
    return "Spreadsheet";
  if (mimeType.includes("presentation") || mimeType.includes("powerpoint"))
    return "Presentation";
  if (mimeType.startsWith("text/")) return "Text";
  return "File";
}

/**
 * Checks if a MIME type is an image that can be displayed inline
 */
export function isDisplayableImage(mimeType: string): boolean {
  return ALLOWED_IMAGE_TYPES.some(type => type === mimeType);
}

/**
 * Checks if a MIME type is a video that can be displayed
 */
export function isDisplayableVideo(mimeType: string): boolean {
  return ALLOWED_VIDEO_TYPES.some(type => type === mimeType);
}
