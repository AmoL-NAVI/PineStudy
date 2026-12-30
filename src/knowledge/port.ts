export interface LinkedNote {
  stableId: string
  source: string
  markdown: string
  links: string[]
  revisionHash: string
}
export interface VaultReader {
  scan(previousHashes: ReadonlyMap<string, string>): AsyncIterable<LinkedNote>
  backlinks(stableId: string): Promise<string[]>
}
