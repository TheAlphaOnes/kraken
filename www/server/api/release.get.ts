const LATEST = 'https://api.github.com/repos/TheAlphaOnes/kraken/releases/latest'

interface Release {
  tag_name: string
  html_url: string
  assets: { name: string; browser_download_url: string }[]
}

/** The newest release and its installers. Kept for ten minutes, because GitHub answers only 60 times in an hour. */
export default defineCachedEventHandler(
  async () => {
    const release = await $fetch<Release>(LATEST, { headers: { 'User-Agent': 'krakencode-website' }, timeout: 8000 })
    const ending = (end: string) => release.assets.find((file) => file.name.endsWith(end))?.browser_download_url ?? null
    return {
      version: release.tag_name.replace(/^v/, ''),
      page: release.html_url,
      files: {
        dmg: ending('.dmg'),
        exe: ending('.exe'),
        msi: ending('.msi'),
        appImage: ending('.AppImage'),
        deb: ending('.deb'),
        rpm: ending('.rpm'),
      },
    }
  },
  { maxAge: 600, name: 'release', getKey: () => 'latest' },
)
