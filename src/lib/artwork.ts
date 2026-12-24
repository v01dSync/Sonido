/**
 * Upgrades Google Music (`=w`/`=s`), Apple/iTunes (`100x100bb`–`600x600bb`), and Spotify CDN
 * album/track cover URLs to crisp high-resolution square assets (up to 1200x1200).
 */
export function upgradeCoverUrl(url: string | null | undefined): string | null {
  if (!url) return null;
  const trimmed = url.trim();
  if (!trimmed) return null;
  if (trimmed.startsWith("data:") || trimmed.startsWith("blob:")) return trimmed;

  if (trimmed.includes("googleusercontent.com") || trimmed.includes("ggpht.com")) {
    return trimmed.replace(/=[ws]\d+[^/?#]*/, "=w1200-h1200-l95-rj");
  }
  if (trimmed.includes("=w")) {
    return trimmed.replace(/=w\d+[^/?#]*/, "=w1200-h1200-l95-rj");
  }
  if (trimmed.includes("mzstatic.com")) {
    return trimmed.replace(/\/\d+x\d+bb/, "/1200x1200bb");
  }
  if (trimmed.includes("scdn.co/image/")) {
    return trimmed
      .replace("ab67616d00004851", "ab67616d0000b273")
      .replace("ab67616d00001e02", "ab67616d0000b273");
  }
  return trimmed;
}
