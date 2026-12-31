//! The module recipe as one test: `ikigai-conformance` walks every endpoint
//! [`ikigai_note::space`] binds and reports every violation at once.
//!
//! The kernel is the one a host builds: this crate's space, the file module at
//! `urn:note:file:path:{path}`, and the store holding the corpus's graph. `enforced_under`: a
//! caller holding the declaration's file read and the graph grant of ANOTHER corpus is refused
//! by the store, with a typed `Denied`.

use std::path::PathBuf;
use std::sync::Arc;

use ikigai_conformance::{Expected, Fixture, Suite};
use ikigai_core::{
    ArgRef, Capability, EndpointSpace, Fallback, Iri, Kernel, Request, Space, UriTemplate, Verb,
};

const OWN: [&str; 11] = [
    "note-vocabulary",
    "note-corpus",
    "note-page",
    "note-page-list",
    "note-block",
    "note-journal",
    "note-tag-scheme",
    "note-tag",
    "note-backlink",
    "note-mention",
    "note-search",
];

const STORE: [&str; 16] = [
    "store-select",
    "store-graph-select",
    "store-ask",
    "store-graph-ask",
    "store-construct",
    "store-graph-construct",
    "store-describe",
    "store-graph-describe",
    "store-info",
    "store-graphs",
    "store-graph-info",
    "store-dump",
    "store-update",
    "store-graph-update",
    "store-load",
    "store-graph-written",
];

const DECLARE: &str = "@prefix note: <https://ikigai-rs.dev/ns/note#> .
<> note:source \"vault\" ; note:journalSource \"vault\" ; note:journalPattern \"journal/{date}.md\" .
";
const DECLARE_OTHER: &str = "@prefix note: <https://ikigai-rs.dev/ns/note#> .
<> note:source \"other\" .
";
const GRAPH: &str = "PREFIX dcterms: <http://purl.org/dc/terms/>
PREFIX skos: <http://www.w3.org/2004/02/skos/core#>
PREFIX note: <https://ikigai-rs.dev/ns/note#>
INSERT DATA { GRAPH <urn:knowledge:graph:source:vault> {
  <urn:knowledge:document:source:vault:id:Home.md> dcterms:title \"Home\" ;
      note:tag <urn:note:concept:name:project> .
  <urn:knowledge:document:source:vault:id:Home.md#b1>
      dcterms:isPartOf <urn:knowledge:document:source:vault:id:Home.md> ;
      note:text \"Welcome to the Garden.\" ; note:blockId \"intro\" .
  <urn:knowledge:document:source:vault:id:Garden.md> dcterms:title \"Garden\" .
  <urn:knowledge:document:source:vault:id:Garden.md#b1>
      dcterms:isPartOf <urn:knowledge:document:source:vault:id:Garden.md> ;
      note:text \"Back [[Home]].\" ; note:linkName \"Home\" .
  <urn:knowledge:document:source:vault:id:journal/2026-12-30.md> dcterms:title \"2026-12-30\" .
  <urn:note:concept:name:project> a skos:Concept ; skos:notation \"project\" .
} }";

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn conforms() {
    let dir =
        Dir(std::env::temp_dir().join(format!("ikigai-note-conformance-{}", std::process::id())));
    std::fs::create_dir_all(dir.0.join("note/corpus")).unwrap();
    std::fs::write(dir.0.join("note/corpus/vault.ttl"), DECLARE).unwrap();
    std::fs::write(dir.0.join("note/corpus/other.ttl"), DECLARE_OTHER).unwrap();
    let files = EndpointSpace::new().bind(
        UriTemplate::parse(ikigai_note::FILE_TEMPLATE).unwrap(),
        ikigai_fs::FileEndpoint::new(dir.0.join("note")).cacheable(),
    );
    let space = Arc::new(ikigai_note::space());
    let spaces: Vec<Arc<dyn Space>> = vec![
        space.clone(),
        Arc::new(files),
        Arc::new(ikigai_store::space(
            ikigai_store::DurableStore::in_memory().unwrap(),
        )),
    ];
    let kernel = Kernel::new(Arc::new(Fallback::new(spaces)));
    let seed = Request::new(
        Verb::Sink,
        Iri::parse("urn:iki:store:graph-update".to_string()).unwrap(),
    )
    .with_arg(
        "graph",
        ArgRef::Inline(b"urn:knowledge:graph:source:vault".to_vec()),
    )
    .with_arg("content", ArgRef::Inline(GRAPH.as_bytes().to_vec()));
    futures::executor::block_on(kernel.issue(seed, &Capability::root())).expect("seeded");

    let files_read = format!("urn:cap:fs:read:{}", dir.0.join("note").display());
    let granted = |corpus: &str| {
        Capability::scoped([
            files_read.clone(),
            ikigai_store::cap_read_graph(&ikigai_knowledge::source_graph(corpus)),
        ])
    };
    let f = |id: &str| Fixture::new(id, Verb::Source).capability(granted("vault"));
    let fixtures = [
        f("note-page").binding("c", "vault").binding("n", "Home"),
        f("note-page-list").binding("c", "vault"),
        f("note-block")
            .binding("c", "vault")
            .binding("n", "Home")
            .binding("id", "intro"),
        f("note-journal")
            .binding("c", "vault")
            .binding("date", "2026-12-30"),
        f("note-tag-scheme").binding("c", "vault"),
        f("note-tag").binding("c", "vault").binding("t", "project"),
        f("note-backlink")
            .binding("c", "vault")
            .binding("n", "Home"),
        f("note-mention")
            .binding("c", "vault")
            .binding("n", "Garden"),
        f("note-search").binding("c", "vault").arg("q", "garden"),
    ];
    let mut suite = Suite::new();
    for id in STORE {
        suite = suite.inherit(
            id,
            "ikigai-store, bound beside the module by the host; this crate reads a corpus's \
             graphs through its scoped doors, and the store's own conformance test covers it",
        );
    }
    let mut suite = suite
        .body_space(space)
        .own_all(OWN)
        .inherit(
            "file",
            "ikigai-fs, the file module a host binds at urn:note:file:path:{path}; its own \
             conformance test covers it",
        )
        .self_named_space("note", ikigai_note::space)
        .vocabulary(ikigai_note::VOCABULARY);
    // The vocabulary is a constant of this build; every other name hangs from the threads of
    // the declaration and the graphs it read.
    suite = suite.pure("note-vocabulary");
    for id in &OWN[1..] {
        suite = suite.cacheable(*id);
    }
    for fixture in fixtures {
        // The same request under ANOTHER corpus's grant: the store refuses the graph read.
        let other = fixture.clone().capability(granted("other"));
        suite = suite.fixture(fixture).enforced_under(other);
    }
    // The declaration reads no graph: what it enforces is the file read, so its probe holds a
    // file read for another directory, which the host's file module refuses.
    suite = suite
        .fixture(f("note-corpus").binding("c", "vault"))
        .enforced_under(
            Fixture::new("note-corpus", Verb::Source)
                .binding("c", "vault")
                .capability(Capability::scoped([format!(
                    "urn:cap:fs:read:{}",
                    dir.0.join("elsewhere").display()
                )])),
        );
    let report = suite.run_blocking(&kernel);
    eprintln!("{report}");
    report.assert_clean_with(&Expected::new().walked(OWN));
    // Every endpoint is observed by every check, and no check is skipped.
    assert!(
        report.unprobed.is_empty(),
        "every endpoint probed: {report}"
    );
    assert_eq!(
        report.checks.skipped().count(),
        0,
        "every check runs: {report}"
    );
}
