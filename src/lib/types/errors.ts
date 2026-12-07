export type FileUploadErrorCode =
  | "FILE_TOO_LARGE"
  | "INVALID_FILE_TYPE"
  | "UPLOAD_FAILED"
  | "NETWORK_ERROR"
  | "DATABASE_ERROR"
  | "UNKNOWN_ERROR";

export interface FileUploadError {
  code: FileUploadErrorCode;
  message: string;
  details?: string;
}
