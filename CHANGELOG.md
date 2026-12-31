# Changelog

Every change a host mounting this module would notice goes here, newest first, under the release
that carries it.

## Unreleased

- The read side (ledger #4824): `urn:note:vocabulary`, the corpus declaration
  `urn:note:corpus:name:{c}`, and the page, page list, block, journal, tag scheme, tag,
  backlink, mention and search names, each a stored SPARQL query over the corpus's
  `urn:knowledge:graph:source:{s}` graphs run under the caller's capability. New dependencies:
  `ikigai-core`, `ikigai-knowledge`, `ikigai-store` (default features off), `oxrdf`, `oxttl`,
  `serde_json`, `percent-encoding`, `async-trait`.
- The `note` pack's mappings, `pack/note/mapping/markdown.rq` and `pack/note/mapping/org.rq`,
  tested over the real ikigai-markdown and ikigai-org lifts of `sample/vault/`, and through
  ikigai-knowledge's own ingest of the vault as two sources in one corpus.
- The `note` pack's six lenses in ikigai-ui's lens format: backlinks, mentions, the tag tree,
  the journal by date, page properties, and the local graph bounded at 1,000 nodes.
- `pack/note/manifest.toml`: every file of the pack, where a host installs it, and its name.
- `ikigai_note::space()` names itself `urn:iki:space:note`, and `ikigai-conformance` 0.16 walks
  every endpoint.

- The repository: a workspace with one empty crate, CI, the agent rules and the accessibility
  statement. No name under `urn:note:` is served yet.
