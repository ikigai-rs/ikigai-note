//! The sample vault end to end, short of knowledge's ingest: each Markdown file of
//! `sample/vault/` is lifted for real by ikigai-markdown with the linked-note profile on, the
//! pack's mapping (`pack/note/mapping/markdown.rq`) is run over its structure by the store,
//! and what it constructs is put in `urn:knowledge:graph:source:vault`, where ingest would
//! put it. Then the urn:note: names answer over it under a scoped grant.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ikigai_core::{
    ArgRef, Capability, EndpointSpace, Error, Fallback, Iri, Kernel, Request, Space, UriTemplate,
    Verb,
};

const MAPPING: &str = include_str!("../../../pack/note/mapping/markdown.rq");
const ORG_MAPPING: &str = include_str!("../../../pack/note/mapping/org.rq");
const DECLARE: &str = "@prefix note: <https://ikigai-rs.dev/ns/note#> .
<> note:source \"vault\" ; note:journalSource \"vault\" ; note:journalPattern \"journal/{date}.md\" .
";

fn vault() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../sample/vault")
}

fn markdown_files(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            markdown_files(&path, base, out);
        } else if path.extension().is_some_and(|e| e == "md" || e == "org") {
            out.push(
                path.strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
}

fn issue(
    kernel: &Kernel,
    iri: &str,
    verb: Verb,
    args: &[(&str, &str)],
    cap: &Capability,
) -> Result<String, Error> {
    let mut request = Request::new(verb, Iri::parse(iri.to_string()).unwrap());
    for (k, v) in args {
        request = request.with_arg(*k, ArgRef::Inline(v.as_bytes().to_vec()));
    }
    futures::executor::block_on(kernel.issue(request, cap))
        .map(|r| String::from_utf8(r.bytes.to_vec()).unwrap())
}

struct Host {
    dir: PathBuf,
    kernel: Kernel,
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn host() -> Host {
    // One directory per host: two tests run at once, and each removes its own when it drops.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "ikigai-note-vault-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(dir.join("note/corpus")).unwrap();
    std::fs::write(dir.join("note/corpus/vault.ttl"), DECLARE).unwrap();
    let files = EndpointSpace::new().bind(
        UriTemplate::parse(ikigai_note::FILE_TEMPLATE).unwrap(),
        ikigai_fs::FileEndpoint::new(dir.join("note")).cacheable(),
    );
    // The org lift reads its `src=` through the kernel: the vault's files, at the names
    // knowledge gives its documents.
    let documents = EndpointSpace::new().bind(
        UriTemplate::parse("urn:knowledge:document:source:vault:id:{path}").unwrap(),
        ikigai_fs::FileEndpoint::new(vault()),
    );
    let spaces: Vec<Arc<dyn Space>> = vec![
        Arc::new(ikigai_note::space()),
        Arc::new(files),
        Arc::new(documents),
        Arc::new(ikigai_org::lift::lift_space()),
        Arc::new(ikigai_store::space(
            ikigai_store::DurableStore::in_memory().unwrap(),
        )),
    ];
    let kernel = Kernel::new(Arc::new(Fallback::new(spaces)));
    let root = Capability::root();
    let source = ikigai_knowledge::source_graph("vault");
    let profile = ikigai_markdown::Profile {
        linked_notes: ikigai_markdown::LinkedNotes {
            wikilink: true,
            tag: true,
            block_id: true,
            property: true,
            embed: true,
        },
        ..Default::default()
    };
    let mut paths = Vec::new();
    markdown_files(&vault(), &vault(), &mut paths);
    for (n, path) in paths.iter().enumerate() {
        let text = std::fs::read_to_string(vault().join(path)).unwrap();
        let document = ikigai_knowledge::document_iri(
            "vault",
            &ikigai_core::encode_name(path).replace("%2F", "/"),
        );
        let doc = ikigai_markdown::DocRef {
            iri: ikigai_store::sparql::NamedNode::new(document.clone()).unwrap(),
            path: path.clone(),
            source: None,
        };
        let structure = format!("urn:test:structure:{n}");
        let org = path.ends_with(".org");
        let triples: String = if org {
            // The org lift answers N-Quads in the document's own graph; the statements are
            // kept and the graph name dropped, as ingest keeps them in the source's graph.
            let quads = issue(
                &kernel,
                "urn:org:lift",
                Verb::Source,
                &[("src", &document)],
                &root,
            )
            .expect("the org lift");
            let graph = format!(" <{document}> .");
            quads
                .lines()
                .map(|l| format!("{} .\n", l.strip_suffix(&graph).expect("one graph")))
                .collect()
        } else {
            ikigai_markdown::lift(&text, &doc, &profile)
                .iter()
                .map(|q| format!("{} {} {} .\n", q.subject, q.predicate, q.object))
                .collect()
        };
        issue(
            &kernel,
            "urn:iki:store:graph-update",
            Verb::Sink,
            &[
                ("graph", &structure),
                (
                    "content",
                    &format!("INSERT DATA {{ GRAPH <{structure}> {{\n{triples}}} }}"),
                ),
            ],
            &root,
        )
        .expect("the structure is stored");
        let mapped = issue(
            &kernel,
            "urn:iki:store:graph-construct",
            Verb::Source,
            &[
                ("graph", &structure),
                ("query", if org { ORG_MAPPING } else { MAPPING }),
                ("as", "application/n-triples"),
            ],
            &root,
        )
        .expect("the mapping runs");
        assert!(
            !mapped.contains("_:"),
            "skolemized, no blank nodes: {mapped}"
        );
        issue(
            &kernel,
            "urn:iki:store:graph-update",
            Verb::Sink,
            &[
                ("graph", &source),
                (
                    "content",
                    &format!("INSERT DATA {{ GRAPH <{source}> {{\n{mapped}}} }}"),
                ),
            ],
            &root,
        )
        .expect("the mapped graph is stored");
    }
    Host { dir, kernel }
}

fn read(h: &Host, iri: &str, args: &[(&str, &str)]) -> Result<String, Error> {
    let cap = Capability::scoped([
        format!("urn:cap:fs:read:{}", h.dir.join("note").display()),
        ikigai_store::cap_read_graph(&ikigai_knowledge::source_graph("vault")),
    ]);
    issue(&h.kernel, iri, Verb::Source, args, &cap)
}

const BIG: &str = "urn:knowledge:document:source:vault:id:Big%20Idea.md";

#[test]
fn the_lifted_vault_answers_every_name() {
    let h = host();
    assert_eq!(
        read(&h, "urn:note:page:corpus:vault", &[]).unwrap(),
        "urn:note:page:corpus:vault:name:2026-12-30\n\
         urn:note:page:corpus:vault:name:2026-12-31\n\
         urn:note:page:corpus:vault:name:Big%20Idea\n\
         urn:note:page:corpus:vault:name:Compost\n\
         urn:note:page:corpus:vault:name:Garden\n\
         urn:note:page:corpus:vault:name:Home\n\
         urn:note:page:corpus:vault:name:Orchard\n\
         urn:note:page:corpus:vault:name:Reading\n\
         urn:note:page:corpus:vault:name:Seeds\n\
         urn:note:page:corpus:vault:name:Tools\n"
    );
    // A page by title and by its `alias::`.
    assert_eq!(
        read(&h, "urn:note:page:corpus:vault:name:BI", &[]).unwrap(),
        format!("{BIG}\n")
    );
    assert_eq!(
        read(&h, "urn:note:page:corpus:vault:name:Big%20Idea", &[]).unwrap(),
        format!("{BIG}\n")
    );
    // `author::` is dcterms:creator.
    let ttl = read(
        &h,
        "urn:note:page:corpus:vault:name:BI",
        &[("as", "text/turtle")],
    )
    .unwrap();
    assert!(
        ttl.contains("http://purl.org/dc/terms/creator") && ttl.contains("Ada"),
        "{ttl}"
    );
    // A block by its caret id.
    let block = read(&h, "urn:note:block:corpus:vault:page:Home:id:intro", &[]).unwrap();
    assert!(
        block.starts_with("urn:knowledge:document:source:vault:id:Home.md"),
        "{block}"
    );
    // A journal day.
    assert_eq!(
        read(&h, "urn:note:journal:corpus:vault:date:2026-12-31", &[]).unwrap(),
        "urn:knowledge:document:source:vault:id:journal/2026-12-31.md\n"
    );
    // Backlinks to Home: Big Idea's link, the journal's, and the org file Orchard's.
    let back = read(&h, "urn:note:backlink:corpus:vault:name:Home", &[]).unwrap();
    assert_eq!(back.lines().count(), 3, "{back}");
    assert!(
        back.contains("Big%20Idea.md")
            && back.contains("journal/2026-12-31.md")
            && back.contains("Orchard.org"),
        "{back}"
    );
    // Backlinks to Big Idea: by title from Home, by alias from Garden.
    let back = read(&h, "urn:note:backlink:corpus:vault:name:BI", &[]).unwrap();
    assert!(
        back.contains("Home.md") && back.contains("Garden.md"),
        "{back}"
    );
    // Tags: the scheme, and `project`'s pages include the narrower `project/alpha`'s.
    assert_eq!(
        read(&h, "urn:note:tag:corpus:vault", &[]).unwrap(),
        "urn:note:tag:corpus:vault:name:alpha\n\
         urn:note:tag:corpus:vault:name:project\n\
         urn:note:tag:corpus:vault:name:project/alpha\n\
         urn:note:tag:corpus:vault:name:project/beta\n"
    );
    assert_eq!(
        read(&h, "urn:note:tag:corpus:vault:name:project", &[]).unwrap(),
        "urn:note:page:corpus:vault:name:Big%20Idea\n\
         urn:note:page:corpus:vault:name:Compost\n\
         urn:note:page:corpus:vault:name:Garden\n\
         urn:note:page:corpus:vault:name:Orchard\n"
    );
    // A mention: Garden's first block names the big idea without linking.
    let mentions = read(&h, "urn:note:mention:corpus:vault:name:Big%20Idea", &[]).unwrap();
    assert!(mentions.contains("Garden.md"), "{mentions}");
    assert!(mentions.contains("Seeds.org"), "{mentions}");
    // Search answers names.
    let found = read(&h, "urn:note:search:corpus:vault", &[("q", "garden")]).unwrap();
    assert!(
        found.starts_with("urn:note:page:corpus:vault:name:Garden\n"),
        "{found}"
    );
    assert!(found.lines().all(|l| l.starts_with("urn:")), "{found}");
}

#[test]
fn the_org_files_give_the_same_links_and_tags() {
    let h = host();
    let orchard = "urn:knowledge:document:source:vault:id:Orchard.org";
    // `#+TITLE:` names the page.
    assert_eq!(
        read(&h, "urn:note:page:corpus:vault:name:Orchard", &[]).unwrap(),
        format!("{orchard}\n")
    );
    // A heading's ID is its block id.
    let block = read(&h, "urn:note:block:corpus:vault:page:Orchard:id:plant", &[]).unwrap();
    assert!(block.starts_with("urn:org:node:document:"), "{block}");
    // `[[Garden]]` in an org file is a backlink of Garden, as `[[Garden]]` in Markdown is.
    let back = read(&h, "urn:note:backlink:corpus:vault:name:Garden", &[]).unwrap();
    assert!(back.contains("Orchard.org"), "{back}");
    assert!(back.contains("journal/2026-12-31.md"), "{back}");
    // A Markdown file's backlink from an org file, and an org file's from an org file.
    let back = read(&h, "urn:note:backlink:corpus:vault:name:Orchard", &[]).unwrap();
    assert!(back.contains("Seeds.org"), "{back}");
    // An org tag, its own or inherited from `#+FILETAGS:`, is a tag like a Markdown `#tag`.
    assert_eq!(
        read(&h, "urn:note:tag:corpus:vault:name:alpha", &[]).unwrap(),
        "urn:note:page:corpus:vault:name:Seeds\n"
    );
    // `:AUTHOR:` in a drawer is dcterms:creator, as `author::` is.
    let ttl = read(
        &h,
        "urn:note:page:corpus:vault:name:Orchard",
        &[("as", "text/turtle")],
    )
    .unwrap();
    assert!(
        ttl.contains("http://purl.org/dc/terms/creator") && ttl.contains("Ada"),
        "{ttl}"
    );
}

/// The pack's lenses, each a `{name}.json` and `{name}.rq` in ikigai-ui's lens format.
const LENSES: [(&str, &str, &str); 6] = [
    (
        "backlink",
        include_str!("../../../pack/note/lens/backlink.json"),
        include_str!("../../../pack/note/lens/backlink.rq"),
    ),
    (
        "mention",
        include_str!("../../../pack/note/lens/mention.json"),
        include_str!("../../../pack/note/lens/mention.rq"),
    ),
    (
        "tag-tree",
        include_str!("../../../pack/note/lens/tag-tree.json"),
        include_str!("../../../pack/note/lens/tag-tree.rq"),
    ),
    (
        "journal",
        include_str!("../../../pack/note/lens/journal.json"),
        include_str!("../../../pack/note/lens/journal.rq"),
    ),
    (
        "property",
        include_str!("../../../pack/note/lens/property.json"),
        include_str!("../../../pack/note/lens/property.rq"),
    ),
    (
        "local-graph",
        include_str!("../../../pack/note/lens/local-graph.json"),
        include_str!("../../../pack/note/lens/local-graph.rq"),
    ),
];

#[test]
fn every_lens_parses_and_reads_the_lifted_vault() {
    let h = host();
    let graph = ikigai_knowledge::source_graph("vault");
    let cap = Capability::scoped([ikigai_store::cap_read_graph(&graph)]);
    for (name, json, query) in LENSES {
        ikigai_ui::lens::Lens::parse(json.as_bytes(), name)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        ikigai_ui::lens::read_only(query, &[]).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        // The lens's focus is the source graph, as `graphs: ["{focus}"]` names it.
        let construct = name == "local-graph";
        let answer = issue(
            &h.kernel,
            if construct {
                "urn:iki:store:graph-construct"
            } else {
                "urn:iki:store:graph-select"
            },
            Verb::Source,
            &[
                ("graph", &graph),
                ("query", query),
                (
                    "as",
                    if construct {
                        "application/n-triples"
                    } else {
                        "text/tab-separated-values"
                    },
                ),
            ],
            &cap,
        )
        .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        // A header and at least one row, or at least one triple.
        let wanted = if construct { 1 } else { 2 };
        assert!(
            answer.lines().count() >= wanted,
            "{name} read nothing:\n{answer}"
        );
    }
}
