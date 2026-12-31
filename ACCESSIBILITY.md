# Accessibility

How this repository approaches accessibility: what it emits that people read, the standard we
aim at, the evidence that exists today and what it does not cover, the barriers we know about,
and how to report one. It is a working agreement for contributors, maintainers and coding agents.
It is not a conformance claim, an Accessibility Conformance Report or a VPAT, and it is not legal
advice.

Adapted from the [ACCESSIBILITY.md template](https://github.com/mgifford/ACCESSIBILITY.md)
(MIT).

## Project information

| Field | Value |
|---|---|
| Project | ikigai-note: a Rust library that serves linked notes as resources under urn:note: |
| Published at | not published |
| Owner | the maintainers of this repository |
| Report a barrier | [a GitHub issue](https://github.com/ikigai-rs/ikigai-note/issues/new) |
| Private channel | [private vulnerability reporting](https://github.com/ikigai-rs/ikigai-note/security/advisories/new), for anything security-sensitive |
| Target | WCAG 2.2 Level AA, for any page or terminal that presents this output |
| Status | Evaluation in progress. No conformance claim. |
| Last reviewed | 2026-12-31 |
| Next review | when the crate first emits an error sentence, a face or a description |

## Commitment

People will read what this crate emits in a terminal, on a host's page, or read aloud by a
screen reader, and an agent will read it as data. An answer that carries its meaning only in
layout, color or a symbol keeps a listener out of what it says. So every sentence this crate
emits will be plain words, the tests will pin those sentences exactly, and this file will say
what has not been tested.

## Scope

### In scope

Each refusal is one sentence that names what was wrong and what to do, pinned exactly by a test
in `crates/ikigai-note/tests/read.rs`:

| Refusal | Sentence | Test |
|---|---|---|
| no page | No page named `{n}` in the corpus `{c}`: check the title or an alias, or list the pages at urn:note:page:corpus:{c}. | `no_page_is_not_found_in_one_sentence` |
| two pages | The name `{n}` names {k} pages in the corpus `{c}` ({each}): give each a distinct title or alias. | `two_candidates_are_a_conflict_naming_each` |
| no block | No block `{id}` on the page `{n}` in the corpus `{c}`: check the block's id. | `a_block_by_id` |
| no journal day | No journal page for {date} in the corpus `{c}`: nothing was written that day. | `a_journal_day_and_a_bad_date` |
| bad date | The date `{date}` is not a day written YYYY-MM-DD: name the journal day as, for example, 2026-12-31. | `a_journal_day_and_a_bad_date` |
| empty search | The search `q` is empty: give the words to search for. | `search_answers_names_only` |
| no corpus | No corpus `{c}` is declared: write corpus/{c}.ttl in the note config home. | `an_undeclared_corpus_is_not_found` |
| corpus name not plain | The corpus name `{c}` is not plain: use letters, digits, `-` and `_` only. | `every_other_refusal_is_one_pinned_sentence` |
| corpus with no source | The corpus `{c}` names no source: add note:source with a knowledge source's name to corpus/{c}.ttl. | `every_other_refusal_is_one_pinned_sentence` |
| no journal declared | The corpus `{c}` declares no journal: add note:journalSource and note:journalPattern to corpus/{c}.ttl. | `every_other_refusal_is_one_pinned_sentence` |
| declaration not Turtle | The corpus declaration corpus/{c}.ttl is not valid Turtle ({the parser's words}): correct the file. | `every_other_refusal_is_one_pinned_sentence` (its start and end; the parser's words are the RDF library's) |
| face not served | The face `{as}` is not served: ask for text/plain or text/turtle. | `every_other_refusal_is_one_pinned_sentence` |
| graph face where there is none | The face `text/turtle` is not served at this name: ask for text/plain. | `a_name_with_no_graph_face_refuses_turtle` |
| past the host's bound | Reading the corpus `{c}` took more time or gave a larger answer than this host allows: ask for something narrower, or ask the host's operator for a larger budget. | `a_read_past_the_hosts_bound_is_one_sentence_in_this_crates_words` |
| source name not plain | The corpus declaration corpus/{c}.ttl names the source `{s}`, which is not a knowledge source's name: use the name of its file under knowledge/source, without .ttl. | `a_declaration_that_cannot_mean_a_journal_or_a_source_says_so` |
| journal pattern with no day | The journal pattern `{p}` in corpus/{c}.ttl has no {date}, so every day would be one page: write {date} where the day goes, for example journal/{date}.md. | `a_declaration_that_cannot_mean_a_journal_or_a_source_says_so` |
| journal in another source | The journal source `{s}` in corpus/{c}.ttl is not one of the corpus's sources: add it as a note:source, or name one that is. | `a_declaration_that_cannot_mean_a_journal_or_a_source_says_so` |
| name not UTF-8 | The {page name, block id, tag, date or corpus name} `{raw}` is not UTF-8 once decoded: percent-encode the name's UTF-8 bytes. | `every_other_refusal_is_one_pinned_sentence` |

A value the caller gave is echoed with each control character, line separator and bidirectional
control written as its escape (`\u{a}`), so a name cannot move a terminal's cursor, add a line to
a sentence or reorder it, and it is cut at 120 characters
(`a_refusal_never_echoes_a_control_character`,
`a_refusal_escapes_what_reorders_or_breaks_it_and_is_never_long`).

The text faces: every list (page list, tag scheme, a tag's pages, backlinks, mentions, search)
is one name per line with nothing else on the line, pinned exactly by the tests above, so it
reads the same aloud as on a screen. An alias rule's text face is one name.

Still to come: the refusals of writes (a block edited after its file changed, a rename that
could not rewrite every link, a write to a read-only source), and each endpoint's own
description, which a client shows as help.

### Not currently in scope

The text of a note: this crate carries a note's words as written and never rewrites them, so
their accessibility is their author's. How a host lays those words out on a page is that host's
statement to make.

## The rules that output follows

When output arrives, it follows the rules ikigai's other libraries follow: one sentence per
refusal that names what was wrong and what to do; no meaning carried by color, symbols or
alignment alone; a list is one name per line, so it reads the same aloud as on a screen; no
terminal control characters from untrusted input; American English.

## Conformance status

No conformance claim.

## Evidence

| Check | Result | Evidence |
|---|---|---|
| Refusal sentences pinned by tests | Pass | all eighteen sentences pinned in `crates/ikigai-note/tests/read.rs` (`cargo test`); seventeen exactly with `assert_eq!`, and the invalid-Turtle sentence by its start and end around the RDF library's words |
| Text faces are one name per line | Pass | every list face asserted exactly in `crates/ikigai-note/tests/read.rs` |
| No terminal control characters from untrusted input | Pass | a refusal escapes each control character it echoes: `a_refusal_never_echoes_a_control_character` sends a newline and an escape sequence in a page name. The list faces hold names only: page names are percent-encoded by `ikigai_core::encode_name`, and block names are IRIs |
| Text faces read by a screen reader | Blocked | no screen-reader session has been run |

## Known limitations

- The invalid-Turtle refusal carries the RDF library's own words about the error, which this
  crate does not pin.
- A caller who lacks a grant hears the store's or the file module's refusal, not this crate's: it
  is several sentences long and names every graph the caller may not read.
- A list face writes a bidirectional control in a file's name as it is, because
  `ikigai_core::encode_name` keeps it, so a hostile file name can reorder its own line.

## Contributor requirements

A pull request that adds output people read lists it under "In scope" above, pins it in a test,
and fills the pull request's `## Accessibility` section with a result for every check: Pass, Fail
or Blocked, with its evidence.

## Reporting a barrier

[Open an issue](https://github.com/ikigai-rs/ikigai-note/issues/new) and put "accessibility"
in its title. Useful details: what you were trying to do, what happened and what you expected,
whether you found a way around it, and your tools and any assistive technology, if you are
comfortable sharing them. You never need to disclose a disability.

Anything security-sensitive, or anything you would rather not post publicly, goes through
[private vulnerability reporting](https://github.com/ikigai-rs/ikigai-note/security/advisories/new).
If neither route works for you, say so in whichever you can reach and we will find another.

## Ownership and review

The maintainers of this repository own this file and review it whenever the crate first emits
output people read.

### Change history

- 2026-12-31: the read side's refusals and text faces (ledger #4824).
- 2026-12-08: first version, for the scaffold.

## References

- [WCAG 2.2](https://www.w3.org/TR/WCAG22/)
- [ikigai-cli's ACCESSIBILITY.md](https://github.com/ikigai-rs/ikigai-cli/blob/main/ACCESSIBILITY.md), the model this file follows
