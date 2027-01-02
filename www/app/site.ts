/** What the pages of the website share: where to write, what there is, and when the legal pages last changed. */
export const REPOSITORY = 'https://github.com/TheAlphaOnes/kraken'
export const TAOHQ = 'https://taohq.org'
export const EMAIL = 'taohq.org@gmail.com'
export const LEGAL_DATE = 'January 2, 2027'

interface Page {
  to: string
  label: string
}

export const DOCS: readonly Page[] = [
  { to: '/docs', label: 'Get started' },
  { to: '/docs/agents', label: 'Agents' },
  { to: '/docs/design', label: 'Design' },
  { to: '/docs/changes', label: 'Changes and Git' },
  { to: '/docs/toolbox', label: 'Toolbox' },
  { to: '/docs/shortcuts', label: 'Shortcuts' },
  { to: '/docs/help', label: 'Help' },
]

export const LEGAL: readonly Page[] = [
  { to: '/privacy', label: 'Privacy' },
  { to: '/terms', label: 'Terms' },
  { to: '/dmca', label: 'Copyright and DMCA' },
  { to: '/security', label: 'Security' },
  { to: '/credits', label: 'Credits' },
]
