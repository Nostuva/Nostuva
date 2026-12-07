export function previewBuildLabel(): string {
  return typeof __NOSTUVA_BUILD_LABEL__ === "string"
    ? __NOSTUVA_BUILD_LABEL__
    : "";
}
