const SCENE_PACKS = /[\\/]src[\\/]lib[\\/]scene[\\/]room[\\/]pack[\\/]/;

// The scene loader fetch()es pack images and the CSP has no connect-src for data: URLs.
export function keepSceneAssetsAsFiles(file: string): false | undefined {
  return SCENE_PACKS.test(file) ? false : undefined;
}
