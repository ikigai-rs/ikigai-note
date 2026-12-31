//! The read side under a host-shaped kernel: this crate's space, the file module the host
//! binds at `urn:note:file:path:{path}`, and the store holding each corpus's graph. Every
//! request runs under a scoped capability, never root (root only seeds the store).

use std::path::PathBuf;
use std::sync::Arc;

use ikigai_core::{
    ArgRef, Capability, EndpointSpace, Error, Fallback, Iri, Kernel, Request, Space, UriTemplate,
    Verb,
};

const VAULT: &str = include_str!("fixtures/vault.ttl");
const WORK: &str = include_str!("fixtures/work.ttl");
const DECLARE_VAULT: &str = "@prefix note: <https://ikigai-rs.dev/ns/note#> .
<> note:source \"vault\" ;
   note:journalSource \"vault\" ;
   note:journalPattern \"journal/{date}.md\" ;
   note:tagScheme <urn:note:tag:corpus:vault> .
";
const DECLARE_WORK: &str = "@prefix note: <https://ikigai-rs.dev/ns/note#> .
<> note:source \"work\" .
";

struct Host {
    dir: PathBuf,
    kernel: Kernel,
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn host(tag: &str) -> Host {
    host_over(tag, ikigai_store::DurableStore::in_memory().unwrap())
}

fn host_over(tag: &str, store: ikigai_store::DurableStore) -> Host {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ikigai-note-{}-{}-{tag}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(dir.join("note/corpus")).unwrap();
    std::fs::write(dir.join("note/corpus/vault.ttl"), DECLARE_VAULT).unwrap();
    std::fs::write(dir.join("note/corpus/work.ttl"), DECLARE_WORK).unwrap();
    let files = EndpointSpace::new().bind(
        UriTemplate::parse(ikigai_note::FILE_TEMPLATE).unwrap(),
        ikigai_fs::FileEndpoint::new(dir.join("note")).cacheable(),
    );
    let spaces: Vec<Arc<dyn Space>> = vec![
        Arc::new(ikigai_note::space()),
        Arc::new(files),
        Arc::new(ikigai_store::space(store)),
    ];
    let kernel = Kernel::new(Arc::new(Fallback::new(spaces)));
    let host = Host { dir, kernel };
    seed(&host, "vault", VAULT);
    seed(&host, "work", WORK);
    host
}

/// Put a corpus's graph in the store, as ingest would.
fn seed(h: &Host, source: &str, turtle: &str) {
    let (prefixes, body): (Vec<&str>, Vec<&str>) =
        turtle.lines().partition(|l| l.starts_with("@prefix"));
    let prefixes: String = prefixes
        .iter()
        .map(|l| {
            let l = l
                .trim_start_matches("@prefix")
                .trim_end()
                .trim_end_matches('.');
            format!("PREFIX {l}\n")
        })
        .collect();
    let graph = ikigai_knowledge::source_graph(source);
    let update = format!(
        "{prefixes}INSERT DATA {{ GRAPH <{graph}> {{\n{}\n}} }}",
        body.join("\n")
    );
    issue(
        h,
        "urn:iki:store:graph-update",
        Verb::Sink,
        &[("graph", &graph), ("content", &update)],
        &Capability::root(),
    )
    .expect("the store takes the graph");
}

fn issue(
    h: &Host,
    iri: &str,
    verb: Verb,
    args: &[(&str, &str)],
    cap: &Capability,
) -> Result<String, Error> {
    let mut request = Request::new(verb, Iri::parse(iri.to_string()).unwrap());
    for (k, v) in args {
        request = request.with_arg(*k, ArgRef::Inline(v.as_bytes().to_vec()));
    }
    futures::executor::block_on(h.kernel.issue(request, cap))
        .map(|r| String::from_utf8(r.bytes.to_vec()).unwrap())
}

/// A caller granted the corpus `corpus`: its declaration's file and its graph, nothing more.
fn grant(h: &Host, corpus: &str) -> Capability {
    Capability::scoped([
        format!("urn:cap:fs:read:{}", h.dir.join("note").display()),
        ikigai_store::cap_read_graph(&ikigai_knowledge::source_graph(corpus)),
    ])
}

fn read(h: &Host, iri: &str) -> Result<String, Error> {
    issue(h, iri, Verb::Source, &[], &grant(h, "vault"))
}

fn detail(e: Error) -> String {
    match e {
        Error::NotFound(s) | Error::Conflict(s) => s,
        Error::Endpoint(s) => s,
        Error::InvalidArgument { detail, .. } | Error::OverBudget { detail } => detail,
        other => panic!("an unexpected refusal: {other:?}"),
    }
}

const HOME: &str = "urn:knowledge:document:source:vault:id:Home.md";
const BIG: &str = "urn:knowledge:document:source:vault:id:Big%20Idea.md";

#[test]
fn the_vocabulary_is_served_as_turtle() {
    let h = host("vocabulary");
    let ttl = read(&h, "urn:note:vocabulary").unwrap();
    assert!(ttl.contains("note:linkName a rdf:Property"));
}

#[test]
fn a_page_by_title_and_by_alias() {
    let h = host("page");
    assert_eq!(
        read(&h, "urn:note:page:corpus:vault:name:Home").unwrap(),
        format!("{HOME}\n")
    );
    assert_eq!(
        read(&h, "urn:note:page:corpus:vault:name:Big%20Idea").unwrap(),
        format!("{BIG}\n")
    );
    assert_eq!(
        read(&h, "urn:note:page:corpus:vault:name:BI").unwrap(),
        format!("{BIG}\n")
    );
}

#[test]
fn a_page_graph_face_states_what_the_graph_says_of_it() {
    let h = host("page-graph");
    let ttl = issue(
        &h,
        "urn:note:page:corpus:vault:name:BI",
        Verb::Source,
        &[("as", "text/turtle")],
        &grant(&h, "vault"),
    )
    .unwrap();
    assert!(ttl.contains("Big Idea") && ttl.contains("BI"), "{ttl}");
}

#[test]
fn no_page_is_not_found_in_one_sentence() {
    let h = host("page-none");
    let e = read(&h, "urn:note:page:corpus:vault:name:Nowhere").unwrap_err();
    assert_eq!(
        detail(e),
        "No page named `Nowhere` in the corpus `vault`: check the title or an alias, or list the pages at urn:note:page:corpus:vault."
    );
}

#[test]
fn two_candidates_are_a_conflict_naming_each() {
    let h = host("page-twin");
    let e = read(&h, "urn:note:page:corpus:vault:name:Twin").unwrap_err();
    assert!(matches!(e, Error::Conflict(_)));
    assert_eq!(
        detail(e),
        "The name `Twin` names 2 pages in the corpus `vault` (urn:knowledge:document:source:vault:id:Other.md, urn:knowledge:document:source:vault:id:Twin.md): give each a distinct title or alias."
    );
}

#[test]
fn the_page_list_names_every_page() {
    let h = host("page-list");
    assert_eq!(
        read(&h, "urn:note:page:corpus:vault").unwrap(),
        "urn:note:page:corpus:vault:name:2026-12-30\n\
         urn:note:page:corpus:vault:name:Big%20Idea\n\
         urn:note:page:corpus:vault:name:Garden\n\
         urn:note:page:corpus:vault:name:Home\n\
         urn:note:page:corpus:vault:name:Other\n\
         urn:note:page:corpus:vault:name:Twin\n"
    );
}

#[test]
fn a_block_by_id() {
    let h = host("block");
    assert_eq!(
        read(&h, "urn:note:block:corpus:vault:page:Home:id:intro").unwrap(),
        format!("{HOME}#block-2\n")
    );
    let e = read(&h, "urn:note:block:corpus:vault:page:Home:id:gone").unwrap_err();
    assert_eq!(
        detail(e),
        "No block `gone` on the page `Home` in the corpus `vault`: check the block's id."
    );
}

#[test]
fn a_journal_day_and_a_bad_date() {
    let h = host("journal");
    assert_eq!(
        read(&h, "urn:note:journal:corpus:vault:date:2026-12-30").unwrap(),
        "urn:knowledge:document:source:vault:id:journal/2026-12-30.md\n"
    );
    let e = read(&h, "urn:note:journal:corpus:vault:date:2026-12-31").unwrap_err();
    assert_eq!(
        detail(e),
        "No journal page for 2026-12-31 in the corpus `vault`: nothing was written that day."
    );
    for bad in ["2026-13-01", "2026-02-30", "yesterday", "2026-1-01"] {
        let e = read(&h, &format!("urn:note:journal:corpus:vault:date:{bad}")).unwrap_err();
        assert_eq!(
            detail(e),
            format!("The date `{bad}` is not a day written YYYY-MM-DD: name the journal day as, for example, 2026-12-31.")
        );
    }
}

#[test]
fn the_tag_scheme_and_a_narrower_tags_pages() {
    let h = host("tag");
    assert_eq!(
        read(&h, "urn:note:tag:corpus:vault").unwrap(),
        "urn:note:tag:corpus:vault:name:project\nurn:note:tag:corpus:vault:name:project/alpha\n"
    );
    let ttl = issue(
        &h,
        "urn:note:tag:corpus:vault",
        Verb::Source,
        &[("as", "text/turtle")],
        &grant(&h, "vault"),
    )
    .unwrap();
    assert!(ttl.contains("skos/core#broader"), "{ttl}");
    assert!(ttl.contains("pageCount"), "{ttl}");
    // `project` is carried by Home and, through the narrower `project/alpha`, by Big Idea.
    assert_eq!(
        read(&h, "urn:note:tag:corpus:vault:name:project").unwrap(),
        "urn:note:page:corpus:vault:name:Big%20Idea\nurn:note:page:corpus:vault:name:Home\n"
    );
    assert_eq!(
        read(&h, "urn:note:tag:corpus:vault:name:project%2Falpha").unwrap(),
        "urn:note:page:corpus:vault:name:Big%20Idea\n"
    );
}

#[test]
fn backlinks_by_title_and_by_alias() {
    let h = host("backlink");
    assert_eq!(
        read(&h, "urn:note:backlink:corpus:vault:name:Big%20Idea").unwrap(),
        format!("urn:knowledge:document:source:vault:id:Garden.md#block-2\n{HOME}#block-1\n")
    );
    assert_eq!(
        read(&h, "urn:note:backlink:corpus:vault:name:Home").unwrap(),
        format!("{BIG}#block-1\n")
    );
}

#[test]
fn mentions_with_no_vector_index_mounted() {
    let h = host("mention");
    assert_eq!(
        read(&h, "urn:note:mention:corpus:vault:name:Big%20Idea").unwrap(),
        "urn:knowledge:document:source:vault:id:Garden.md#block-1\n"
    );
}

#[test]
fn search_answers_names_only() {
    let h = host("search");
    let found = issue(
        &h,
        "urn:note:search:corpus:vault",
        Verb::Source,
        &[("q", "garden")],
        &grant(&h, "vault"),
    )
    .unwrap();
    assert_eq!(
        found,
        "urn:note:page:corpus:vault:name:Garden\n\
         urn:knowledge:document:source:vault:id:Home.md#block-1\n\
         urn:knowledge:document:source:vault:id:journal/2026-12-30.md#block-1\n"
    );
    // A hostile query is a value, never syntax.
    let hostile = issue(
        &h,
        "urn:note:search:corpus:vault",
        Verb::Source,
        &[("q", "\" ) } } DROP ALL #")],
        &grant(&h, "vault"),
    )
    .unwrap();
    assert_eq!(hostile, "");
    let e = issue(
        &h,
        "urn:note:search:corpus:vault",
        Verb::Source,
        &[("q", "  ")],
        &grant(&h, "vault"),
    )
    .unwrap_err();
    assert_eq!(
        detail(e),
        "The search `q` is empty: give the words to search for."
    );
}

#[test]
fn a_grant_for_one_corpus_answers_nothing_of_another() {
    let h = host("grant");
    // Granted `work`: its pages are answered.
    assert_eq!(
        issue(
            &h,
            "urn:note:page:corpus:work",
            Verb::Source,
            &[],
            &grant(&h, "work")
        )
        .unwrap(),
        "urn:note:page:corpus:work:name:Secret%20Plan\n"
    );
    // Granted only `vault`: every name of `work` is refused by the store, and a search of
    // the vault never reaches the work corpus's text.
    for iri in [
        "urn:note:page:corpus:work",
        "urn:note:page:corpus:work:name:Secret%20Plan",
        "urn:note:tag:corpus:work",
        "urn:note:backlink:corpus:work:name:Secret%20Plan",
    ] {
        let e = read(&h, iri).unwrap_err();
        assert!(matches!(e, Error::Denied(_)), "{iri}: {e:?}");
    }
    let e = issue(
        &h,
        "urn:note:search:corpus:work",
        Verb::Source,
        &[("q", "secret")],
        &grant(&h, "vault"),
    )
    .unwrap_err();
    assert!(matches!(e, Error::Denied(_)), "{e:?}");
    let found = issue(
        &h,
        "urn:note:search:corpus:vault",
        Verb::Source,
        &[("q", "secret")],
        &grant(&h, "vault"),
    )
    .unwrap();
    assert_eq!(found, "");
}

#[test]
fn an_undeclared_corpus_is_not_found() {
    let h = host("undeclared");
    let e = read(&h, "urn:note:page:corpus:nope").unwrap_err();
    assert_eq!(
        detail(e),
        "No corpus `nope` is declared: write corpus/nope.ttl in the note config home."
    );
}

#[test]
fn every_other_refusal_is_one_pinned_sentence() {
    let h = host("refusals");
    let dir = h.dir.join("note/corpus");
    std::fs::write(dir.join("empty.ttl"), "<> <urn:x:y> \"z\" .\n").unwrap();
    std::fs::write(dir.join("broken.ttl"), "<> <urn:x:y> .\n").unwrap();
    std::fs::write(
        dir.join("nojournal.ttl"),
        "<> <https://ikigai-rs.dev/ns/note#source> \"vault\" .\n",
    )
    .unwrap();
    let e = read(&h, "urn:note:page:corpus:a.b").unwrap_err();
    assert_eq!(
        detail(e),
        "The corpus name `a.b` is not plain: use letters, digits, `-` and `_` only."
    );
    let e = read(&h, "urn:note:page:corpus:empty").unwrap_err();
    assert_eq!(
        detail(e),
        "The corpus `empty` names no source: add note:source with a knowledge source's name to corpus/empty.ttl."
    );
    let e = read(&h, "urn:note:journal:corpus:nojournal:date:2026-12-30").unwrap_err();
    assert_eq!(
        detail(e),
        "The corpus `nojournal` declares no journal: add note:journalSource and note:journalPattern to corpus/nojournal.ttl."
    );
    match read(&h, "urn:note:page:corpus:broken").unwrap_err() {
        Error::Endpoint(sentence) => assert!(
            sentence.starts_with("The corpus declaration corpus/broken.ttl is not valid Turtle (")
                && sentence.ends_with("): correct the file."),
            "{sentence}"
        ),
        other => panic!("{other:?}"),
    }
    let e = issue(
        &h,
        "urn:note:page:corpus:vault:name:Home",
        Verb::Source,
        &[("as", "text/html")],
        &grant(&h, "vault"),
    )
    .unwrap_err();
    assert_eq!(
        detail(e),
        "The face `text/html` is not served: ask for text/plain or text/turtle."
    );
    let e = read(&h, "urn:note:page:corpus:vault:name:%FF").unwrap_err();
    assert_eq!(
        detail(e),
        "The page name `%FF` is not UTF-8 once decoded: percent-encode the name's UTF-8 bytes."
    );
}

#[test]
fn a_refusal_never_echoes_a_control_character() {
    let h = host("control");
    // A newline and an escape character in a page name, percent-encoded as a name must be.
    let e = read(&h, "urn:note:page:corpus:vault:name:Gone%0A%1B%5B2J").unwrap_err();
    assert_eq!(
        detail(e),
        "No page named `Gone\\u{a}\\u{1b}[2J` in the corpus `vault`: check the title or an alias, or list the pages at urn:note:page:corpus:vault."
    );
}

#[test]
fn a_tag_counts_pages_and_never_the_blocks_that_carry_it() {
    let h = host("tag-count");
    let ttl = issue(
        &h,
        "urn:note:tag:corpus:vault",
        Verb::Source,
        &[("as", "text/turtle")],
        &grant(&h, "vault"),
    )
    .unwrap();
    // `project/alpha` is on one block of one page; `project` is on Home, and on Big Idea
    // through the narrower tag.
    let count = |concept: &str| {
        ttl.split(" .\n")
            .find(|node| node.starts_with(&format!("<urn:note:concept:name:{concept}>")))
            .and_then(|node| node.split("pageCount> ").nth(1))
            .and_then(|rest| rest.split_whitespace().next())
            .map(str::to_string)
    };
    assert_eq!(count("project%2Falpha").as_deref(), Some("1"), "{ttl}");
    assert_eq!(count("project").as_deref(), Some("2"), "{ttl}");
}

#[test]
fn a_name_with_no_graph_face_refuses_turtle() {
    let h = host("text-only");
    for (iri, args) in [
        ("urn:note:corpus:name:vault", vec![]),
        ("urn:note:page:corpus:vault", vec![]),
        ("urn:note:tag:corpus:vault:name:project", vec![]),
        ("urn:note:mention:corpus:vault:name:Home", vec![]),
        ("urn:note:search:corpus:vault", vec![("q", "garden")]),
    ] {
        let args: Vec<_> = args.into_iter().chain([("as", "text/turtle")]).collect();
        let e = issue(&h, iri, Verb::Source, &args, &grant(&h, "vault")).unwrap_err();
        assert_eq!(
            detail(e),
            "The face `text/turtle` is not served at this name: ask for text/plain.",
            "{iri}"
        );
    }
}

#[test]
fn a_refusal_escapes_what_reorders_or_breaks_it_and_is_never_long() {
    let h = host("shown");
    let e = read(&h, "urn:note:page:corpus:a%0Ab").unwrap_err();
    assert_eq!(
        detail(e),
        "The corpus name `a\\u{a}b` is not plain: use letters, digits, `-` and `_` only."
    );
    // A right-to-left override, an isolate and a line separator.
    let e = read(
        &h,
        "urn:note:page:corpus:vault:name:x%E2%80%AEy%E2%81%A6z%E2%80%A8",
    )
    .unwrap_err();
    assert_eq!(
        detail(e),
        "No page named `x\\u{202e}y\\u{2066}z\\u{2028}` in the corpus `vault`: check the title or an alias, or list the pages at urn:note:page:corpus:vault."
    );
    let long = "x".repeat(100_000);
    let e = read(&h, &format!("urn:note:page:corpus:vault:name:{long}")).unwrap_err();
    assert_eq!(
        detail(e),
        format!("No page named `{}…` in the corpus `vault`: check the title or an alias, or list the pages at urn:note:page:corpus:vault.", "x".repeat(120))
    );
}

#[test]
fn a_declaration_that_cannot_mean_a_journal_or_a_source_says_so() {
    let h = host("declaration");
    let declare = |name: &str, body: &str| {
        std::fs::write(
            h.dir.join(format!("note/corpus/{name}.ttl")),
            format!("@prefix note: <https://ikigai-rs.dev/ns/note#> .\n<> {body} .\n"),
        )
        .unwrap();
    };
    declare(
        "nodate",
        "note:source \"vault\" ; note:journalSource \"vault\" ; note:journalPattern \"Home.md\"",
    );
    declare("elsewhere", "note:source \"vault\" ; note:journalSource \"work\" ; note:journalPattern \"journal/{date}.md\"");
    declare(
        "spaced",
        "note:source \"vault urn:knowledge:graph:source:work\"",
    );
    // Before, every day of this corpus was the page Home.
    let e = read(&h, "urn:note:journal:corpus:nodate:date:1999-01-01").unwrap_err();
    assert_eq!(
        detail(e),
        "The journal pattern `Home.md` in corpus/nodate.ttl has no {date}, so every day would be one page: write {date} where the day goes, for example journal/{date}.md."
    );
    // Before, "nothing was written that day", whatever was.
    let e = read(&h, "urn:note:journal:corpus:elsewhere:date:2026-12-30").unwrap_err();
    assert_eq!(
        detail(e),
        "The journal source `work` in corpus/elsewhere.ttl is not one of the corpus's sources: add it as a note:source, or name one that is."
    );
    // Before, one source's name read as two graphs.
    let e = issue(
        &h,
        "urn:note:page:corpus:spaced",
        Verb::Source,
        &[],
        &Capability::root(),
    )
    .unwrap_err();
    assert_eq!(
        detail(e),
        "The corpus declaration corpus/spaced.ttl names the source `vault urn:knowledge:graph:source:work`, which is not a knowledge source's name: use the name of its file under knowledge/source, without .ttl."
    );
}

#[test]
fn a_read_past_the_hosts_bound_is_one_sentence_in_this_crates_words() {
    use ikigai_store::budget::{AnswerBound, AnswerBudget};
    let store = ikigai_store::DurableStore::in_memory()
        .unwrap()
        .with_answer_budget(AnswerBudget::new(AnswerBound::new(2, 1 << 20).unwrap()));
    let h = host_over("budget", store);
    let e = read(&h, "urn:note:page:corpus:vault").unwrap_err();
    assert!(matches!(e, Error::OverBudget { .. }), "{e:?}");
    assert_eq!(
        detail(e),
        "Reading the corpus `vault` took more time or gave a larger answer than this host allows: ask for something narrower, or ask the host's operator for a larger budget."
    );
}
