import { VideoDecodeError } from "./videoDecodeError";

const MEDIA_ERR_DECODE = 3;
const MEDIA_ERR_SRC_NOT_SUPPORTED = 4;

type FailedVideo = {
  error: Pick<MediaError, "code" | "message"> | null;
  currentSrc: string;
  src: string;
};

type Fetcher = (
  input: string,
  init: { headers: Record<string, string> },
) => Promise<Pick<Response, "ok" | "body">>;

async function serverServedBytes(src: string, fetcher: Fetcher) {
  try {
    const response = await fetcher(src, { headers: { Range: "bytes=0-0" } });
    void response.body?.cancel();
    return response.ok;
  } catch {
    return false;
  }
}

export async function classifyVideoError(
  video: FailedVideo,
  fetcher: Fetcher = (input, init) => fetch(input, init),
): Promise<Error> {
  const message = video.error?.message || "Video failed to load";
  const code = video.error?.code;
  if (code === MEDIA_ERR_DECODE) return new VideoDecodeError(message);
  const unsupported = code === MEDIA_ERR_SRC_NOT_SUPPORTED;
  if (
    unsupported &&
    (await serverServedBytes(video.currentSrc || video.src, fetcher))
  ) {
    return new VideoDecodeError(message);
  }
  return new Error(message);
}
