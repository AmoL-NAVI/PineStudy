import type { Draft } from '../memory/native'
// Future adapters can only propose content for explicit normalization and review.
// No file handles, network calls, scheduling or write access are exposed.
export interface CardProposal {
  version: 1
  source: 'obsidian' | 'ai'
  sourceId: string
  revisionHash: string
  originalFields: ReadonlyArray<{ name: string; value: string }>
  tags: readonly string[]
  drafts: ReadonlyArray<{ ordinal: number; draft: Draft }>
}
export interface ProposalAdapter {
  propose(
    input: Readonly<{
      sourceId: string
      revisionHash: string
      markdown: string
    }>,
  ): Promise<readonly CardProposal[]>
}
