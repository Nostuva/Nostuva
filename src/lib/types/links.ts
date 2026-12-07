export type LinkJobState = "pending" | "ready" | "retry" | "disabled";
export type LinkDisabledReason =
  | "privacy"
  | "private_address"
  | "non_html"
  | "too_large"
  | "unsupported_platform";
export type ScreenshotRole = "phone" | "desktop";

export interface LinkImage {
  contentHash: string;
  sourceUrl: string | null;
}

export interface ScreenshotReference {
  role: ScreenshotRole;
  contentHash: string;
  width: number;
  height: number;
}

export interface LinkDetails {
  [key: string]: unknown;
  schemaVersion: 1;
  resolvedUrl: string | null;
  title: string | null;
  description: string | null;
  readableText: string;
  mainImage: LinkImage | null;
  icon: LinkImage | null;
  screenshots: ScreenshotReference[];
  fetchedAt: number | null;
  capturedAt: number | null;
  site: unknown;
}

export interface LinkJob {
  jobId: string;
  memoryId: string;
  sourceUrl: string;
  fetchGeneration: string;
  captureGeneration: string;
  fetchState: LinkJobState;
  captureState: LinkJobState;
  attempts: number;
  retryAt: number | null;
  lastError: string | null;
  disabledReason: LinkDisabledReason | null;
}

export interface LinkMemory {
  memoryId: string;
  sourceUrl: string;
  title: string | null;
  description: string | null;
  details: LinkDetails;
  job: LinkJob | null;
  mode: "automatic" | "manual";
}

export interface CreateLinkInput {
  url: string;
  requestId?: string;
  spaceId?: string;
}

export interface UpdateLinkInput {
  memoryId: string;
  expectedSourceUrl: string;
  expectedTitle: string | null;
  expectedDescription: string | null;
  url: string;
  title: string | null;
  description: string | null;
}
