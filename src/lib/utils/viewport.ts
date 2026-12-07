export function viewportForPlatform(content: string, platform: string): string {
  return platform === "ios" ? `${content}, maximum-scale=1` : content;
}
