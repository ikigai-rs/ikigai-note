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
| Published at | not published: a scaffold |
| Owner | the maintainers of this repository |
| Report a barrier | [a GitHub issue](https://github.com/ikigai-rs/ikigai-note/issues/new) |
| Private channel | [private vulnerability reporting](https://github.com/ikigai-rs/ikigai-note/security/advisories/new), for anything security-sensitive |
| Target | WCAG 2.2 Level AA, for any page or terminal that presents this output |
| Status | Evaluation in progress. No conformance claim. |
| Last reviewed | 2026-12-08 |
| Next review | when the crate first emits an error sentence, a face or a description |

## Commitment

People will read what this crate emits in a terminal, on a host's page, or read aloud by a
screen reader, and an agent will read it as data. An answer that carries its meaning only in
layout, color or a symbol keeps a listener out of what it says. So every sentence this crate
emits will be plain words, the tests will pin those sentences exactly, and this file will say
what has not been tested.

## Scope

### In scope

Nothing yet. The repository is a scaffold: the crate has no functions. As it adds output
people read, each kind is listed here with its form and its test:

- the sentences that refuse a request (a page that does not exist, a block edited after its
  file changed, a rename that could not rewrite every link, a write to a read-only source);
- the text faces of its names (a page, a block, a tag's pages, a search's answers);
- each endpoint's own description, which a client shows as help.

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

No conformance claim. There is no output to evaluate yet.

## Evidence

| Check | Result | Evidence |
|---|---|---|
| Refusal sentences pinned by tests | Blocked | the crate emits no refusal yet |
| Text faces read by a screen reader | Blocked | no face exists yet; no screen-reader session has been run |

## Known limitations

None known, because nothing is emitted yet.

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

- 2026-12-08: first version, for the scaffold.

## References

- [WCAG 2.2](https://www.w3.org/TR/WCAG22/)
- [ikigai-cli's ACCESSIBILITY.md](https://github.com/ikigai-rs/ikigai-cli/blob/main/ACCESSIBILITY.md), the model this file follows
