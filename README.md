# ikigai-note

Linked notes as resources for [ikigai](https://github.com/ikigai-rs): the names of pages, blocks,
journals, tags and annotations under `urn:note:`, composed over a knowledge graph a host has
already lifted from files.

The module holds almost no state and parses no format. A file becomes structure in a lift
([ikigai-markdown](https://github.com/ikigai-rs/ikigai-markdown),
[ikigai-org](https://github.com/ikigai-rs/ikigai-org)), and structure becomes documents and
passages in [ikigai-knowledge](https://github.com/ikigai-rs/ikigai-knowledge). This module gives
those the names a person who keeps notes expects:

- a **page** is the document whose title or alias is its name, and a page that does not exist
  answers NotFound, which is what "create this page" hangs from;
- a **block** is the passage the lift gave an id;
- a **journal** page is the page for a date, by the pattern its source declares;
- a **tag** is a SKOS concept and the pages that carry it;
- **search** answers names, never text;
- an **annotation** is a Web Annotation on a passage, kept in an overlay graph, and the only way
  to write on a source whose files may not be written.

Its writes are the code a composition cannot be: capturing a block, editing one block of a file
at the revision it was read at (a file changed meanwhile refuses with Conflict), and renaming a
page with every link to it, as one change that refuses as a whole if any file moved.

A host mounts it. The first is
[ikigai-notebook](https://github.com/ikigai-rs/ikigai-notebook).

Status: the read side is built and tested (`crates/ikigai-note/tests/read.rs`,
`tests/vault.rs`, `tests/conformance.rs`). The `note` pack has its two mappings, and
`tests/ingest.rs` ingests the sample vault with ikigai-knowledge's own ingest and reads the
names over it. The pack's six lenses and its manifest are
built; the reading workspace is not. Writes are a later change. Nothing is published. What a host
still has to supply before the pack works end to end is under "What a host supplies" below.

## The resource map, as built

Every name but the vocabulary reads the corpus declaration first, then asks the store's scoped
doors (`urn:iki:store:graph-select`, `urn:iki:store:graph-construct`) over the corpus's graphs,
one `urn:knowledge:graph:source:{s}` per declared source, under the CALLER's capability. The
queries are files in `crates/ikigai-note/src/query/`; every value a query takes (a name, an id,
`q=`) reaches the store as a term through `bindings=`, built by `ikigai_store::sparql`, never
spliced into the text. Every query carries the store's `budget=` of 5,000 milliseconds
(`QUERY_BUDGET_MS`), which can only lower the caller's own time budget. No query recurses over
request input.

| name | kind | answer | query |
|---|---|---|---|
| `urn:note:vocabulary` | resource | the terms this crate adds, as Turtle | none |
| `urn:note:corpus:name:{c}` | atom | the declaration `corpus/{c}.ttl` read through `urn:note:file:path:{path}`: its sources, one per line | none |
| `urn:note:page:corpus:{c}:name:{n}` | alias rule | the document whose `dcterms:title` or `skos:altLabel` is `{n}`; as Turtle, what the graph states of it. None: NotFound. More than one: Conflict naming each | `page.rq`, `describe.rq` |
| `urn:note:page:corpus:{c}` | composition | every page name, one per line | `page-list.rq` |
| `urn:note:block:corpus:{c}:page:{n}:id:{id}` | alias rule | the block of that page whose `note:blockId` is `{id}` | `page.rq`, `block.rq`, `describe.rq` |
| `urn:note:journal:corpus:{c}:date:{date}` | alias rule | the knowledge document at the declared pattern for that day; anything but a real `YYYY-MM-DD` is InvalidArgument | `journal.rq`, `describe.rq` |
| `urn:note:tag:corpus:{c}` | composition | every tag's name; as Turtle, each a `skos:Concept` with `skos:broader` and `note:pageCount` | `tag-scheme.rq`, `tag-scheme-graph.rq` |
| `urn:note:tag:corpus:{c}:name:{t}` | composition | the pages carrying `{t}` or a narrower tag | `tag.rq` |
| `urn:note:backlink:corpus:{c}:name:{n}` | composition | every block that links to the page by its title or an alias; as Turtle, each `dcterms:isPartOf` its page | `backlink.rq`, `backlink-graph.rq` |
| `urn:note:mention:corpus:{c}:name:{n}` | composition | blocks on other pages whose text holds the title or an alias and that do not link to it | `mention.rq` |
| `urn:note:search:corpus:{c}` (`q=`) | composition | pages (by name) whose title or alias holds `q`, then blocks (by IRI) whose text does; names only | `search.rq` |

Faces: `text/plain` by default, one name per line; `text/turtle` where the table says so. Each
endpoint declares `urn:cap:fs:read:*` (the declaration's read, enforced by the host's file
module) and `urn:cap:store:read:graph:*` (enforced by the store as the exact graph's grant).

### The corpus declaration

A knowledge source has one lift and one mapping, so a vault of Markdown and org files is two
sources, one per format, and its corpus names both (`tests/ingest.rs`).

```turtle
@prefix note: <https://ikigai-rs.dev/ns/note#> .
<> note:source "vault" ;                      # a knowledge source; one or more
   note:journalSource "vault" ;
   note:journalPattern "journal/{date}.md" ;
   note:tagScheme <urn:note:tag:corpus:vault> .
```

A `note:source` is a knowledge source's plain name. `note:journalPattern` is the day's path in its
source, written as the file is named on disk (`Daily Notes/{date}.md`), and must hold `{date}`;
`note:journalSource` must be one of the corpus's sources. `note:tagScheme` is not read yet.

Every read of a corpus needs the caller's grant on the graph of EVERY source it declares. A caller
who lacks one is refused by the store, which names the graph; the answer is never quietly partial.

A name is matched as written: case matters, and so does Unicode normalization (`é` as one
character is not `e` with an accent). A title is a file's name without its folder, so two files of
one name in two folders are a Conflict. A mention is a match of letters, not of words: the page
`Art` is mentioned by "start".

### The graph the names read

What a mapping writes into a source's graph, and what the queries read:

| statement | meaning |
|---|---|
| `<page> dcterms:title "…"` | a page and its title; the page is the knowledge document |
| `<page> skos:altLabel "…"` | an alias |
| `<block> dcterms:isPartOf <page>` | a block of a page |
| `<block> note:text "…"` | the block's text, which mentions and search read |
| `<block> note:blockId "…"` | the id the lift gave the block |
| `<block> note:linkName "…"` | a link, by the name it gives its target (resolved on read: a mapping sees one document) |
| `<page or block> note:tag <concept>` | a tag; `<concept> a skos:Concept ; skos:notation "a/b" ; skos:broader <parent>` |
## The `note` pack

`pack/note/` holds data only: two mappings, six lenses, and `manifest.toml`, which lists every
file, where a host installs it under its config home, and the name the host serves it at.
`tests/ingest.rs` installs the pack from the manifest and checks it lists every file once.

- `mapping/markdown.rq`: the SPARQL CONSTRUCT a knowledge source names as its
  `knowledge:mapping`, run over the structure ikigai-markdown lifts with its linked-note profile
  switched on (`md:wikilink`, `md:tag`, `md:blockAddress`, `md:property`, `md:embed`). It writes
  the graph above, with no blank nodes. `tests/vault.rs` lifts `sample/vault/` with the real
  lift, runs this mapping in the store, and reads every name over the result.
- `mapping/org.rq`: the same graph from ikigai-org's `urn:org:lift`. `#+TITLE:` is the title and
  `#+ALIAS:` an alias. A heading, a paragraph or a list item is a block, and a heading's `ID` property is
  its id. `[[target]]` is a link. A heading's tags, its own or inherited from `#+FILETAGS:`,
  are tags. Org tags name no broader tag. `tests/vault.rs`
  (`the_org_files_give_the_same_links_and_tags`) lifts the vault's two org files through the
  real lift. A file with no `#+TITLE:` is titled by its file name, still percent-encoded.

- `lens/`: six lenses in ikigai-ui's lens format (`{name}.json` and `{name}.rq`): `backlink`
  (list), `mention` (list), `tag-tree` (tree), `journal` (list, newest first), `property`
  (table) and `local-graph` (graph, bounded at 1,000 nodes). Each lens's focus is a source's
  graph, `urn:knowledge:graph:source:{s}`, named by `"graphs": ["{focus}"]`, because a lens
  can only build the graphs it reads from its focus. `tests/vault.rs`
  (`every_lens_parses_and_reads_the_lifted_vault`) parses each lens with
  `ikigai_ui::lens::Lens::parse`, checks its query with `ikigai_ui::lens::read_only`, and runs
  it over the lifted vault.

### What a host supplies

Two pieces the pack needs are in no published crate, so a host that installs the pack alone gets
no Markdown page and no lens:

- **A lift that turns the linked-note profile on and names the file.** ikigai-knowledge calls the
  declared lift with `src=` alone. `urn:markdown:lift` then lifts neither links, tags nor
  properties, and states the document's whole name as its `md:path`, so every title is wrong.
  `NoteMarkdownLift` in `tests/ingest.rs` is a lift that does both, written for the test.
- **A Source on each source's graph.** A lens names `urn:knowledge:graph:source:{s}` in its
  `graphs`, and ikigai-ui reads that name through the kernel. ikigai-knowledge serves only Sink
  there, so each lens is refused. The tests run the lenses' queries against the store instead.

A Markdown page's title is its file name without `.md`. A property whose key a mapping knows
becomes a statement in Dublin Core or SKOS:

| Markdown | org (keyword or drawer property) | predicate |
|---|---|---|
| `alias:: X` | `#+ALIAS: X` | `skos:altLabel` |
| `author:: X` | `AUTHOR` | `dcterms:creator` |
| `date:: X` | `DATE` | `dcterms:date` |
| `source:: X` | `SOURCE` | `dcterms:source` |
| `description:: X` | `DESCRIPTION` | `dcterms:description` |

Any other key is left out. `[[Name]]` and `![[Name]]` become `note:linkName "Name"` on their
block. `#a/b` becomes the concept `urn:note:concept:name:a%2Fb`, `skos:broader` the concept of
`a`.

## License

MIT OR Apache-2.0.
