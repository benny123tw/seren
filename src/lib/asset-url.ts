import { convertFileSrc, isTauri } from "@tauri-apps/api/core";

export const localAssetUrl = (path?: string | null) => {
  if (!path) {
    return undefined;
  }

  return isTauri() ? convertFileSrc(path) : path;
};
