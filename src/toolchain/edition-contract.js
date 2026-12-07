const COMPACT_RESULT_WILDCARD_01 = Object.freeze({
  grammar: 'compact-result-wildcard@0.1',
  header: 're 0.1 compact',
  result_binding: 'wildcard-only',
  statement: 'effect-call-only',
  version: '0.1',
})

const COMPACT_RESULT_BINDING_02 = Object.freeze({
  grammar: 'compact-result-binding@0.2',
  header: 're 0.2 compact',
  result_binding: 'branch-local-result-payload',
  statement: 'effect-call-only',
  version: '0.2',
})

// Edition selection is deliberately not inferred from the header's shape or
// from the latest grammar profile. A later grammar gets its own registration
// and dispatch; it cannot make a 0.1 header acquire new binding semantics.
export const LANGUAGE_EDITION_CONTRACT = Object.freeze({
  editions: Object.freeze([COMPACT_RESULT_WILDCARD_01, COMPACT_RESULT_BINDING_02]),
  module_surface: Object.freeze({
    header: 're 1.0 compact',
    relationship: 'separate-surface-not-a-language-edition',
  }),
  schema: 're.language-edition-contract@0.1.0',
})

export function languageEdition(version) {
  return LANGUAGE_EDITION_CONTRACT.editions.find(
    (edition) => edition.version === version,
  ) ?? null
}
