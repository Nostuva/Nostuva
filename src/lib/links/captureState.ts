import type { LinkMemory, LinkDisabledReason } from "$lib/types/links";

interface CapturePresentation {
  kind: "pending" | "replacing" | "disabled" | "failed" | "manual" | "ready";
  detailsMessage: string | undefined;
  message: string | undefined;
  action: string | undefined;
}

export function platformSupportsCapture(platform: string): boolean {
  return platform !== "windows" && platform !== "android";
}

const disabledMessages: Record<LinkDisabledReason, string> = {
  privacy: "Link capture is switched off in Privacy settings.",
  private_address: "This address is kept as a link without a capture.",
  non_html: "This file is kept as a link without a capture.",
  too_large: "This file is over 500 MB, so it is kept as a link.",
  unsupported_platform: "Page details are available here without screenshots.",
};

// A reason the link itself was kept plain; it applies on every platform, unlike screenshots.
function linkReason(link: LinkMemory): LinkDisabledReason | undefined {
  const reason = link.job?.disabledReason;
  return reason && reason !== "unsupported_platform" ? reason : undefined;
}

export function linkFetchingLabel(platform: string): string {
  return platformSupportsCapture(platform)
    ? "Fetch link details and screenshots"
    : "Fetch link details";
}

export function captureSectionVisible(
  link: LinkMemory,
  supported = true,
): boolean {
  return (
    link.details.screenshots.length > 0 ||
    linkReason(link) !== undefined ||
    (supported && link.job?.disabledReason !== "unsupported_platform")
  );
}

export function captureState(
  link: LinkMemory,
  supported = true,
): CapturePresentation {
  const { job, details } = link;
  const hasCapture = details.screenshots.length > 0;
  const pending = job?.captureState === "pending";
  const disabled = job?.captureState === "disabled";
  const detailsMessage =
    job?.fetchState === "pending" && details.fetchedAt === null
      ? "Details pending. Your link is saved."
      : job?.fetchState === "retry" ||
          (details.fetchedAt !== null &&
            (!details.title?.trim() || !details.description?.trim()))
        ? "Some page details are unavailable."
        : undefined;

  if (supported && pending) {
    return {
      kind: hasCapture ? "replacing" : "pending",
      detailsMessage,
      message: hasCapture
        ? "Replacing the capture. The previous screenshots stay until it finishes."
        : "Capture pending.",
      action: undefined,
    };
  }
  if (!supported || disabled) {
    const recoverable =
      supported &&
      link.mode === "automatic" &&
      job?.disabledReason === null &&
      (job.lastError === "Link changed. Capture again to refresh it." ||
        job.lastError === "Capture again to finish this link.");
    const insecure =
      supported &&
      link.mode === "automatic" &&
      job?.disabledReason === null &&
      job.lastError === "insecure_page";
    const reason = linkReason(link);
    return {
      kind: "disabled",
      detailsMessage,
      message: reason
        ? disabledMessages[reason]
        : !supported
          ? hasCapture
            ? undefined
            : disabledMessages.unsupported_platform
          : recoverable
            ? (job?.lastError ?? undefined)
            : insecure
              ? "This page isn't secure. Nostuva kept its details without new screenshots."
              : ((job?.disabledReason &&
                  disabledMessages[job.disabledReason]) ??
                "This link is kept without a capture."),
      action: recoverable || insecure ? "Capture again" : undefined,
    };
  }
  if (job?.captureState === "retry") {
    return {
      kind: "failed",
      detailsMessage,
      message: hasCapture
        ? "The new capture failed. Your previous screenshots are still here."
        : "The page could not be captured. Your link is saved.",
      action: "Try capture again",
    };
  }
  if (link.mode === "manual" && !hasCapture) {
    return {
      kind: "manual",
      detailsMessage: undefined,
      message:
        "Nothing is fetched in this protected Space until you choose Capture.",
      action: "Capture",
    };
  }
  return {
    kind: "ready",
    detailsMessage,
    message: hasCapture ? undefined : "No screenshots saved yet.",
    action: hasCapture ? "Capture again" : "Capture",
  };
}
