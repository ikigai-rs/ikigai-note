//! Linked notes as resources, under `urn:note:`: the read side.
//!
//! A person who keeps linked notes thinks in pages, blocks, backlinks, tags and a daily
//! journal. Underneath, those are documents and blocks in a knowledge graph that a host lifted
//! from Markdown and org files and ingested with `ikigai-knowledge` into
//! `urn:knowledge:graph:source:{s}`. This crate gives them their names. Every name is a stored
//! SPARQL query over the corpus's graphs (a composition), or an alias rule whose answer is the
//! name of the thing it stands for; the queries are files under `src/query/`, and every value
//! a query takes is bound as a TERM through the store's `bindings=`, never spliced into the
//! text.
//!
//! The crate parses no note format and opens no file, socket or process: the corpus
//! declaration is read through `urn:note:file:path:{path}`, which the host binds, and every
//! query is a request to `urn:iki:store:graph-select` or `urn:iki:store:graph-construct`, under
//! the CALLER's capability. It adds no policy of its own: a caller who may not read a corpus's
//! graph is answered exactly what the store answers.
#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use async_trait::async_trait;
use ikigai_core::{
    encode_name, ArgRef, ArgSpec, Description, Endpoint, EndpointSpace, Error, Invocation, Iri,
    ReprType, Representation, Request, Result, UriTemplate, Verb,
};
use ikigai_store::sparql::{bindings_json, Literal, NamedNode, Term};

/// The namespace of the few terms this crate adds.
pub const NOTE: &str = "https://ikigai-rs.dev/ns/note#";
/// Where the vocabulary is served, as Turtle.
pub const VOCABULARY_IRI: &str = "urn:note:vocabulary";
/// The vocabulary's Turtle.
pub const VOCABULARY: &str = include_str!("vocabulary.ttl");
/// The template the host binds a file module at, jailed to the config home's `note` directory.
pub const FILE_TEMPLATE: &str = "urn:note:file:path:{path}";
/// The prefix of [`FILE_TEMPLATE`].
pub const FILE_PREFIX: &str = "urn:note:file:path:";
/// A corpus declaration: the file `corpus/{c}.ttl` read through [`FILE_TEMPLATE`].
pub const CORPUS_TEMPLATE: &str = "urn:note:corpus:name:{c}";
/// A page, by title or alias.
pub const PAGE_TEMPLATE: &str = "urn:note:page:corpus:{c}:name:{n}";
/// Every page name in a corpus.
pub const PAGE_LIST_TEMPLATE: &str = "urn:note:page:corpus:{c}";
/// A block of a page, by the id the lift gave it.
pub const BLOCK_TEMPLATE: &str = "urn:note:block:corpus:{c}:page:{n}:id:{id}";
/// A journal day.
pub const JOURNAL_TEMPLATE: &str = "urn:note:journal:corpus:{c}:date:{date}";
/// The corpus's tags as a SKOS scheme.
pub const TAG_SCHEME_TEMPLATE: &str = "urn:note:tag:corpus:{c}";
/// The pages carrying a tag or a narrower one.
pub const TAG_TEMPLATE: &str = "urn:note:tag:corpus:{c}:name:{t}";
/// The blocks that link to a page.
pub const BACKLINK_TEMPLATE: &str = "urn:note:backlink:corpus:{c}:name:{n}";
/// The blocks that mention a page without linking to it.
pub const MENTION_TEMPLATE: &str = "urn:note:mention:corpus:{c}:name:{n}";
/// A text search, `q=`, answering names.
pub const SEARCH_TEMPLATE: &str = "urn:note:search:corpus:{c}";

/// The store's scoped SELECT, one or several named graphs.
const GRAPH_SELECT: &str = "urn:iki:store:graph-select";
/// The store's scoped CONSTRUCT.
const GRAPH_CONSTRUCT: &str = "urn:iki:store:graph-construct";
/// What every endpoint here declares of the store: some named-graph read. The store enforces
/// the exact graph's grant, `urn:cap:store:read:graph:<graph>`.
const STORE_GRAPH_READ: &str = "urn:cap:store:read:graph:*";
/// What the corpus declaration's read takes: the host's file module enforces the exact path.
const FS_READ: &str = "urn:cap:fs:read:*";
const XSD_STRING: &str = "http://www.w3.org/2001/XMLSchema#string";
const XSD_DATE: &str = "http://www.w3.org/2001/XMLSchema#date";
const TEXT: &str = "text/plain";
const TURTLE: &str = "text/turtle";
const RESULTS_JSON: &str = "application/sparql-results+json";
/// The time every query here may take, in milliseconds, sent as the store's `budget=`, which
/// can only lower the caller's own budget: a note's names answer in a moment or not at all.
pub const QUERY_BUDGET_MS: u32 = 5_000;

const Q_PAGE: &str = include_str!("query/page.rq");
const Q_PAGE_LIST: &str = include_str!("query/page-list.rq");
const Q_DESCRIBE: &str = include_str!("query/describe.rq");
const Q_JOURNAL: &str = include_str!("query/journal.rq");
const Q_BLOCK: &str = include_str!("query/block.rq");
const Q_BACKLINK: &str = include_str!("query/backlink.rq");
const Q_BACKLINK_GRAPH: &str = include_str!("query/backlink-graph.rq");
const Q_MENTION: &str = include_str!("query/mention.rq");
const Q_TAG: &str = include_str!("query/tag.rq");
const Q_TAG_SCHEME: &str = include_str!("query/tag-scheme.rq");
const Q_TAG_SCHEME_GRAPH: &str = include_str!("query/tag-scheme-graph.rq");
const Q_SEARCH: &str = include_str!("query/search.rq");

/// A page's name: `urn:note:page:corpus:{c}:name:{n}`, each value percent-encoded by the
/// shared helper.
///
/// ```
/// assert_eq!(
///     ikigai_note::page_iri("vault", "Big Idea"),
///     "urn:note:page:corpus:vault:name:Big%20Idea"
/// );
/// ```
pub fn page_iri(corpus: &str, name: &str) -> String {
    format!(
        "urn:note:page:corpus:{}:name:{}",
        encode_name(corpus),
        encode_name(name)
    )
}

/// The module's space: every name of the map, bound most specific first (a final `{var}`
/// captures the remainder, so the shorter templates come after the longer ones).
pub fn space() -> EndpointSpace {
    let bind = |space: EndpointSpace, template: &str, kind: Kind| {
        space.bind(
            UriTemplate::parse(template).expect("a valid template"),
            Note(kind),
        )
    };
    let space = EndpointSpace::new();
    let space = bind(space, VOCABULARY_IRI, Kind::Vocabulary);
    let space = bind(space, CORPUS_TEMPLATE, Kind::Corpus);
    let space = bind(space, PAGE_TEMPLATE, Kind::Page);
    let space = bind(space, PAGE_LIST_TEMPLATE, Kind::PageList);
    let space = bind(space, BLOCK_TEMPLATE, Kind::Block);
    let space = bind(space, JOURNAL_TEMPLATE, Kind::Journal);
    let space = bind(space, TAG_TEMPLATE, Kind::Tag);
    let space = bind(space, TAG_SCHEME_TEMPLATE, Kind::TagScheme);
    let space = bind(space, BACKLINK_TEMPLATE, Kind::Backlink);
    let space = bind(space, MENTION_TEMPLATE, Kind::Mention);
    bind(space, SEARCH_TEMPLATE, Kind::Search).named(ikigai_core::space_iri("note"))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Vocabulary,
    Corpus,
    Page,
    PageList,
    Block,
    Journal,
    TagScheme,
    Tag,
    Backlink,
    Mention,
    Search,
}

struct Note(Kind);

/// A corpus declaration, as read from its Turtle.
#[derive(Debug, Default)]
struct Corpus {
    name: String,
    sources: BTreeSet<String>,
    journal_source: Option<String>,
    journal_pattern: Option<String>,
}

impl Corpus {
    /// The corpus's graphs, one per source, separated by spaces as `graph=` takes them.
    fn graphs(&self) -> String {
        self.sources
            .iter()
            .map(|s| ikigai_knowledge::source_graph(s))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn binding(inv: &Invocation<'_>, name: &str) -> Result<String> {
    let raw = inv
        .bindings
        .get(name)
        .ok_or_else(|| Error::MissingArgument(name.to_string()))?;
    let spoken = match name {
        "c" => "corpus name",
        "n" => "page name",
        "id" => "block id",
        "t" => "tag",
        "date" => "date",
        other => other,
    };
    percent_encoding::percent_decode_str(raw)
        .decode_utf8()
        .map(|s| s.into_owned())
        .map_err(|_| Error::InvalidArgument {
            name: name.to_string(),
            detail: format!(
                "The {spoken} `{}` is not UTF-8 once decoded: percent-encode the name's UTF-8 bytes.",
                shown(raw)
            ),
        })
}

/// The most characters of a caller's value a refusal echoes.
const SHOWN_CHARS: usize = 120;

/// A caller's value as a refusal echoes it: a control character, a line or paragraph
/// separator or a bidirectional control is written as its escape (`\u{a}`), so a name cannot
/// move a terminal's cursor, add a line to the sentence or reorder it; past
/// [`SHOWN_CHARS`] characters it is cut, and `…` says so.
fn shown(value: &str) -> String {
    let mut chars = value.chars();
    let mut out: String = chars
        .by_ref()
        .take(SHOWN_CHARS)
        .map(|c| {
            let hidden = c.is_control()
                || matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
            if hidden {
                c.escape_unicode().to_string()
            } else {
                c.to_string()
            }
        })
        .collect();
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

/// A journal pattern's path as knowledge spells a document's id: every byte but the
/// unreserved ones and `/` percent-encoded, which is `ikigai_fs::encode_file_path`'s rule
/// (pinned against it in `tests/ingest.rs`). Not called there: that crate opens files, and this
/// one must not depend on it outside its tests.
const DOCUMENT_PATH: percent_encoding::AsciiSet = percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~')
    .remove(b'/');

/// A corpus name is one plain segment, so it never reads as a longer name's parts.
fn check_corpus(corpus: &str) -> Result<()> {
    let plain = !corpus.is_empty()
        && corpus
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if plain {
        Ok(())
    } else {
        Err(Error::InvalidArgument {
            name: "c".to_string(),
            detail: format!(
                "The corpus name `{}` is not plain: use letters, digits, `-` and `_` only.",
                shown(corpus)
            ),
        })
    }
}

/// `YYYY-MM-DD`, a real day.
fn check_date(date: &str) -> Result<()> {
    let b = date.as_bytes();
    let shape = b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
    let real = shape && {
        let year: u32 = date[0..4].parse().unwrap_or(0);
        let month: u32 = date[5..7].parse().unwrap_or(0);
        let day: u32 = date[8..10].parse().unwrap_or(0);
        let leap =
            (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 0,
        };
        (1..=days).contains(&day)
    };
    if real {
        Ok(())
    } else {
        Err(Error::InvalidArgument {
            name: "date".to_string(),
            detail: format!(
                "The date `{}` is not a day written YYYY-MM-DD: name the journal day as, for example, 2026-12-31.",
                shown(date)
            ),
        })
    }
}

fn iri(text: &str) -> Result<Iri> {
    Iri::parse(text.to_string())
        .map_err(|e| Error::Endpoint(format!("`{text}` is not an IRI: {e}")))
}

/// Read and parse the corpus declaration `corpus/{c}.ttl`, through the host's file module,
/// under the caller's capability.
async fn corpus(inv: &Invocation<'_>, name: &str) -> Result<Corpus> {
    check_corpus(name)?;
    let file = format!("{FILE_PREFIX}corpus/{name}.ttl");
    let repr = match inv.source(&iri(&file)?).await {
        Ok(repr) => repr,
        Err(Error::NotFound(_)) | Err(Error::Unresolved(_)) => {
            inv.depends_on(file.as_str());
            return Err(Error::NotFound(format!(
                "No corpus `{name}` is declared: write corpus/{name}.ttl in the note config home."
            )));
        }
        Err(e) => return Err(e),
    };
    let base = format!("urn:note:corpus:name:{name}");
    let mut corpus = Corpus {
        name: name.to_string(),
        ..Corpus::default()
    };
    let malformed = |detail: String| {
        Error::Endpoint(format!(
            "The corpus declaration corpus/{name}.ttl is not valid Turtle ({detail}): correct the file."
        ))
    };
    let parser = oxttl::TurtleParser::new()
        .with_base_iri(base.clone())
        .map_err(|e| malformed(e.to_string()))?;
    for triple in parser.for_slice(&repr.bytes) {
        let triple = triple.map_err(|e| malformed(e.to_string()))?;
        let oxrdf::NamedOrBlankNode::NamedNode(subject) = &triple.subject else {
            continue;
        };
        if subject.as_str() != base {
            continue;
        }
        let value = match &triple.object {
            oxrdf::Term::Literal(l) => l.value().to_string(),
            oxrdf::Term::NamedNode(n) => n.as_str().to_string(),
            _ => continue,
        };
        match triple.predicate.as_str().strip_prefix(NOTE) {
            Some("source") => {
                // Knowledge's own rule for a source's name. Unchecked, a space in it would
                // read as a second graph in the store's `graph=`.
                let plain = !value.is_empty()
                    && value
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
                if !plain {
                    return Err(Error::Endpoint(format!(
                        "The corpus declaration corpus/{name}.ttl names the source `{}`, which is not a knowledge source's name: use the name of its file under knowledge/source, without .ttl.",
                        shown(&value)
                    )));
                }
                corpus.sources.insert(value);
            }
            Some("journalSource") => corpus.journal_source = Some(value),
            Some("journalPattern") => corpus.journal_pattern = Some(value),
            _ => {}
        }
    }
    if corpus.sources.is_empty() {
        return Err(Error::NotFound(format!(
            "The corpus `{name}` names no source: add note:source with a knowledge source's name to corpus/{name}.ttl."
        )));
    }
    Ok(corpus)
}

/// A query's bindings, each value a TERM, serialized by the store's shared helper.
fn terms(pairs: &[(&str, Term)]) -> String {
    bindings_json(pairs.iter().map(|(k, v)| (*k, v.clone())))
}

fn literal(text: &str) -> Term {
    Term::from(Literal::new_simple_literal(text))
}

fn named(text: &str) -> Result<Term> {
    NamedNode::new(text)
        .map(Term::from)
        .map_err(|e| Error::Endpoint(format!("`{text}` is not an IRI: {e}")))
}

/// The store's refusal of a read past a bound, in this crate's words: the store's own sentence
/// advises on joins and a `budget=` argument, and a caller of these names can change neither.
fn past_budget(corpus: &Corpus, error: Error) -> Error {
    let refused = || {
        Error::OverBudget {
        detail: format!(
            "Reading the corpus `{}` took more time or gave a larger answer than this host allows: ask for something narrower, or ask the host's operator for a larger budget.",
            corpus.name
        ),
    }
    };
    match error {
        // Past its time, the store answers `OverBudget`; past its rows or bytes,
        // `InvalidArgument` on `query`, an argument no caller here gave.
        Error::OverBudget { .. } => refused(),
        Error::InvalidArgument { name, .. } if name == "query" => refused(),
        other => other,
    }
}

/// Run a stored SELECT over the corpus's graphs; the rows, each a map of variable to value.
async fn select(
    inv: &Invocation<'_>,
    corpus: &Corpus,
    query: &str,
    bindings: &[(&str, Term)],
) -> Result<Vec<serde_json::Map<String, serde_json::Value>>> {
    let request = Request::new(Verb::Source, iri(GRAPH_SELECT)?)
        .with_arg("graph", ArgRef::Inline(corpus.graphs().into_bytes()))
        .with_arg("query", ArgRef::Inline(query.as_bytes().to_vec()))
        .with_arg("bindings", ArgRef::Inline(terms(bindings).into_bytes()))
        .with_arg(
            "budget",
            ArgRef::Inline(QUERY_BUDGET_MS.to_string().into_bytes()),
        )
        .with_arg("as", ArgRef::Inline(RESULTS_JSON.as_bytes().to_vec()));
    let repr = inv
        .issue(request)
        .await
        .map_err(|e| past_budget(corpus, e))?;
    let parsed: serde_json::Value = serde_json::from_slice(&repr.bytes)
        .map_err(|e| Error::Endpoint(format!("the store answered rows that are not JSON: {e}")))?;
    Ok(parsed["results"]["bindings"]
        .as_array()
        .map(|rows| rows.iter().filter_map(|r| r.as_object().cloned()).collect())
        .unwrap_or_default())
}

/// Run a stored CONSTRUCT over the corpus's graphs, answered as Turtle.
async fn construct(
    inv: &Invocation<'_>,
    corpus: &Corpus,
    query: &str,
    bindings: &[(&str, Term)],
) -> Result<Representation> {
    let request = Request::new(Verb::Source, iri(GRAPH_CONSTRUCT)?)
        .with_arg("graph", ArgRef::Inline(corpus.graphs().into_bytes()))
        .with_arg("query", ArgRef::Inline(query.as_bytes().to_vec()))
        .with_arg("bindings", ArgRef::Inline(terms(bindings).into_bytes()))
        .with_arg(
            "budget",
            ArgRef::Inline(QUERY_BUDGET_MS.to_string().into_bytes()),
        )
        .with_arg("as", ArgRef::Inline(TURTLE.as_bytes().to_vec()));
    let repr = inv
        .issue(request)
        .await
        .map_err(|e| past_budget(corpus, e))?;
    Ok(Representation::new(
        ReprType::new(TURTLE),
        repr.bytes.to_vec(),
    ))
}

fn value(row: &serde_json::Map<String, serde_json::Value>, var: &str) -> Option<String> {
    row.get(var)?.get("value")?.as_str().map(str::to_string)
}

/// The rows' values of `var`, one per line, in the order the query sorted them.
fn lines<I: IntoIterator<Item = String>>(values: I) -> Representation {
    let mut out = String::new();
    let mut seen = BTreeSet::new();
    for v in values {
        if seen.insert(v.clone()) {
            out.push_str(&v);
            out.push('\n');
        }
    }
    Representation::new(ReprType::new(TEXT), out.into_bytes())
}

/// The face asked for: `text/plain` (the default) or `text/turtle`.
fn wants_turtle(inv: &Invocation<'_>) -> Result<bool> {
    match inv.optional_str("as")? {
        None | Some(TEXT) => Ok(false),
        Some(TURTLE) => Ok(true),
        Some(other) => Err(Error::InvalidArgument {
            name: "as".to_string(),
            detail: format!(
                "The face `{}` is not served: ask for text/plain or text/turtle.",
                shown(other)
            ),
        }),
    }
}

/// Refuse any face but text for a name that has only that one.
fn text_only(inv: &Invocation<'_>) -> Result<()> {
    if wants_turtle(inv)? {
        return Err(Error::InvalidArgument {
            name: "as".to_string(),
            detail: "The face `text/turtle` is not served at this name: ask for text/plain."
                .to_string(),
        });
    }
    Ok(())
}

/// The one page `name` names, or NotFound, or Conflict naming each candidate.
///
/// Counted in Rust because the three outcomes are three different answers (a name, a
/// NotFound, a Conflict naming each candidate), and a query answers rows, never a refusal.
async fn resolve_page(inv: &Invocation<'_>, corpus: &Corpus, name: &str) -> Result<String> {
    let rows = select(inv, corpus, Q_PAGE, &[("name", literal(name))]).await?;
    let pages: BTreeSet<String> = rows.iter().filter_map(|r| value(r, "page")).collect();
    match pages.len() {
        0 => Err(Error::NotFound(format!(
            "No page named `{name}` in the corpus `{c}`: check the title or an alias, or list the pages at urn:note:page:corpus:{c}.",
            name = shown(name),
            c = corpus.name
        ))),
        1 => Ok(pages.into_iter().next().expect("one page")),
        n => Err(Error::Conflict(format!(
            "The name `{name}` names {n} pages in the corpus `{c}` ({list}): give each a distinct title or alias.",
            name = shown(name),
            c = corpus.name,
            list = pages.into_iter().collect::<Vec<_>>().join(", ")
        ))),
    }
}

/// The text or graph face of the thing an alias rule resolved to.
async fn alias_face(inv: &Invocation<'_>, corpus: &Corpus, target: &str) -> Result<Representation> {
    if wants_turtle(inv)? {
        construct(inv, corpus, Q_DESCRIBE, &[("focus", named(target)?)]).await
    } else {
        Ok(lines([target.to_string()]))
    }
}

#[async_trait]
impl Endpoint for Note {
    async fn invoke(&self, inv: &Invocation<'_>) -> Result<Representation> {
        let kind = self.0;
        if kind == Kind::Vocabulary {
            return Ok(
                Representation::new(ReprType::new(TURTLE), VOCABULARY.as_bytes().to_vec())
                    .cacheable(),
            );
        }
        let name = binding(inv, "c")?;
        let corpus = corpus(inv, &name).await?;
        let answer = match kind {
            Kind::Vocabulary => unreachable!("answered above"),
            Kind::Corpus => {
                text_only(inv)?;
                // The declaration as read: its sources, one name per line.
                lines(corpus.sources.iter().cloned())
            }
            Kind::Page => {
                let n = binding(inv, "n")?;
                let page = resolve_page(inv, &corpus, &n).await?;
                alias_face(inv, &corpus, &page).await?
            }
            Kind::PageList => {
                text_only(inv)?;
                // The query answers titles; each NAME is built by the shared encoder, as in
                // the tag arm below.
                let rows = select(inv, &corpus, Q_PAGE_LIST, &[]).await?;
                lines(
                    rows.iter()
                        .filter_map(|r| value(r, "title"))
                        .map(|t| page_iri(&corpus.name, &t)),
                )
            }
            Kind::Block => {
                let n = binding(inv, "n")?;
                let id = binding(inv, "id")?;
                let page = resolve_page(inv, &corpus, &n).await?;
                let rows = select(
                    inv,
                    &corpus,
                    Q_BLOCK,
                    &[("name", literal(&n)), ("id", literal(&id))],
                )
                .await?;
                let block = rows
                    .iter()
                    .filter(|r| value(r, "page").as_deref() == Some(page.as_str()))
                    .find_map(|r| value(r, "block"))
                    .ok_or_else(|| {
                        Error::NotFound(format!(
                            "No block `{id}` on the page `{n}` in the corpus `{c}`: check the block's id.",
                            id = shown(&id),
                            n = shown(&n),
                            c = corpus.name
                        ))
                    })?;
                alias_face(inv, &corpus, &block).await?
            }
            Kind::Journal => {
                let date = binding(inv, "date")?;
                check_date(&date)?;
                let (Some(source), Some(pattern)) =
                    (&corpus.journal_source, &corpus.journal_pattern)
                else {
                    return Err(Error::NotFound(format!(
                        "The corpus `{c}` declares no journal: add note:journalSource and note:journalPattern to corpus/{c}.ttl.",
                        c = corpus.name
                    )));
                };
                if !pattern.contains("{date}") {
                    return Err(Error::Endpoint(format!(
                        "The journal pattern `{}` in corpus/{c}.ttl has no {{date}}, so every day would be one page: write {{date}} where the day goes, for example journal/{{date}}.md.",
                        shown(pattern),
                        c = corpus.name
                    )));
                }
                if !corpus.sources.contains(source) {
                    return Err(Error::Endpoint(format!(
                        "The journal source `{}` in corpus/{c}.ttl is not one of the corpus's sources: add it as a note:source, or name one that is.",
                        shown(source),
                        c = corpus.name
                    )));
                }
                // The journal day is an alias onto knowledge's own document name: the
                // pattern's path, with the day put in, under the declared source.
                let day = pattern.replace("{date}", &date);
                let path = percent_encoding::utf8_percent_encode(&day, &DOCUMENT_PATH).to_string();
                let document = ikigai_knowledge::document_iri(source, &path);
                let rows = select(inv, &corpus, Q_JOURNAL, &[("page", named(&document)?)]).await?;
                if rows.is_empty() {
                    return Err(Error::NotFound(format!(
                        "No journal page for {date} in the corpus `{c}`: nothing was written that day.",
                        c = corpus.name
                    )));
                }
                alias_face(inv, &corpus, &document).await?
            }
            Kind::TagScheme => {
                if wants_turtle(inv)? {
                    construct(inv, &corpus, Q_TAG_SCHEME_GRAPH, &[]).await?
                } else {
                    // Tag names built by the shared encoder, as in the tag arm below.
                    let rows = select(inv, &corpus, Q_TAG_SCHEME, &[]).await?;
                    lines(rows.iter().filter_map(|r| value(r, "tag")).map(|t| {
                        format!(
                            "urn:note:tag:corpus:{}:name:{}",
                            encode_name(&corpus.name),
                            encode_name(&t)
                        )
                    }))
                }
            }
            Kind::Tag => {
                text_only(inv)?;
                let t = binding(inv, "t")?;
                let rows = select(inv, &corpus, Q_TAG, &[("tag", literal(&t))]).await?;
                // A page's NAME is built from its title by the shared encoder: SPARQL has
                // ENCODE_FOR_URI, which encodes `:` and `/` differently from the helper the
                // rest of the ecosystem names things with.
                lines(
                    rows.iter()
                        .filter_map(|r| value(r, "title"))
                        .map(|t| page_iri(&corpus.name, &t)),
                )
            }
            Kind::Backlink => {
                let n = binding(inv, "n")?;
                resolve_page(inv, &corpus, &n).await?;
                if wants_turtle(inv)? {
                    construct(inv, &corpus, Q_BACKLINK_GRAPH, &[("name", literal(&n))]).await?
                } else {
                    let rows = select(inv, &corpus, Q_BACKLINK, &[("name", literal(&n))]).await?;
                    lines(rows.iter().filter_map(|r| value(r, "block")))
                }
            }
            Kind::Mention => {
                text_only(inv)?;
                let n = binding(inv, "n")?;
                resolve_page(inv, &corpus, &n).await?;
                let rows = select(inv, &corpus, Q_MENTION, &[("name", literal(&n))]).await?;
                lines(rows.iter().filter_map(|r| value(r, "block")))
            }
            Kind::Search => {
                text_only(inv)?;
                let q = inv.inline_str("q")?.trim().to_string();
                if q.is_empty() {
                    return Err(Error::InvalidArgument {
                        name: "q".to_string(),
                        detail: "The search `q` is empty: give the words to search for."
                            .to_string(),
                    });
                }
                let rows = select(inv, &corpus, Q_SEARCH, &[("q", literal(&q))]).await?;
                // Names only, never text: a page by its name (built by the shared encoder, as
                // in the tag arm), a block by its IRI.
                lines(rows.iter().filter_map(|r| {
                    value(r, "title")
                        .map(|t| page_iri(&corpus.name, &t))
                        .or_else(|| value(r, "block"))
                }))
            }
        };
        Ok(answer.cacheable())
    }

    fn describe(&self) -> Description {
        let c = || {
            ArgSpec::new("c")
                .summary("the corpus's name: the file corpus/{c}.ttl")
                .class(XSD_STRING)
                .binding()
        };
        let n = || {
            ArgSpec::new("n")
                .summary("a page's title or one of its aliases, percent-encoded")
                .class(XSD_STRING)
                .binding()
        };
        let face = || {
            ArgSpec::new("as")
                .summary("the face: text/plain (default, one name per line) or text/turtle")
                .class(XSD_STRING)
                .optional()
        };
        let base = |id: &str, title: &str, summary: &str| {
            Description::new(id)
                .title(title)
                .summary(summary)
                .verb(Verb::Source)
                .verb(Verb::Meta)
                .requires(FS_READ)
                .requires(STORE_GRAPH_READ)
        };
        match self.0 {
            Kind::Vocabulary => Description::new("note-vocabulary")
                .title("Note vocabulary")
                .summary("The few terms ikigai-note adds, as Turtle.")
                .verb(Verb::Source)
                .verb(Verb::Meta)
                .output(TURTLE),
            Kind::Corpus => Description::new("note-corpus")
                .title("Note corpus")
                .summary("A corpus declaration, corpus/{c}.ttl read through urn:note:file:path:{path}: the knowledge sources it names, one per line.")
                .verb(Verb::Source)
                .verb(Verb::Meta)
                .requires(FS_READ)
                .input(c())
                .output(TEXT),
            Kind::Page => base("note-page", "Note page", "The page whose title or alias is {n}: its document's name, or its statements as Turtle. None: NotFound. More than one: Conflict, naming each.")
                .input(c()).input(n()).input(face()).output(TEXT).output(TURTLE),
            Kind::PageList => base("note-page-list", "Note pages", "Every page name in the corpus, one per line.")
                .input(c()).output(TEXT),
            Kind::Block => base("note-block", "Note block", "The block of page {n} to which the lift gave the id {id}.")
                .input(c()).input(n())
                .input(ArgSpec::new("id").summary("the block's id").class(XSD_STRING).binding())
                .input(face()).output(TEXT).output(TURTLE),
            Kind::Journal => base("note-journal", "Note journal day", "The page at the corpus's journal pattern for the day {date}, YYYY-MM-DD.")
                .input(c())
                .input(ArgSpec::new("date").summary("the day, YYYY-MM-DD").class(XSD_DATE).binding())
                .input(face()).output(TEXT).output(TURTLE),
            Kind::TagScheme => base("note-tag-scheme", "Note tags", "Every tag of the corpus; as Turtle, each a SKOS concept with its broader tag and its page count.")
                .input(c()).input(face()).output(TEXT).output(TURTLE),
            Kind::Tag => base("note-tag", "Note tag", "The pages carrying the tag {t} or a narrower one, one name per line.")
                .input(c())
                .input(ArgSpec::new("t").summary("the tag, as written without its hash").class(XSD_STRING).binding())
                .output(TEXT),
            Kind::Backlink => base("note-backlink", "Note backlinks", "Every block that links to the page {n}, one per line; as Turtle, each with its page.")
                .input(c()).input(n()).input(face()).output(TEXT).output(TURTLE),
            Kind::Mention => base("note-mention", "Note mentions", "The blocks whose text holds the page's title or an alias and that do not link to it, one per line.")
                .input(c()).input(n()).output(TEXT),
            Kind::Search => base("note-search", "Note search", "A text match over titles, aliases and block text: names only (pages and blocks), one per line, never text.")
                .input(c())
                .input(ArgSpec::new("q").summary("the words to search for").class(XSD_STRING))
                .output(TEXT),
        }
    }
}
