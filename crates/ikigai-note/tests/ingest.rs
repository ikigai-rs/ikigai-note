//! The sample vault through ikigai-knowledge's own ingest, as a host runs it. The vault is
//! two knowledge sources, because a source has one mapping: `vault-md` (`**/*.md`, lifted by
//! the host's linked-note Markdown lift with the pack's `markdown.rq`) and `vault-org`
//! (`**/*.org`, lifted by `urn:org:lift` with the pack's `org.rq`). One corpus names both.
//! Ingest writes `urn:knowledge:graph:source:{s}`; the urn:note: names then read both graphs.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use ikigai_core::{
    ArgRef, Capability, Description, Endpoint, EndpointSpace, Error, Fallback, Invocation, Iri,
    Kernel, ReprType, Representation, Request, Space, UriTemplate, Verb,
};

const CORPUS: &str = "@prefix note: <https://ikigai-rs.dev/ns/note#> .
<> note:source \"vault-md\", \"vault-org\" ;
   note:journalSource \"vault-md\" ;
   note:journalPattern \"journal/{date}.md\" .
";

/// The host's linked-note Markdown lift: `urn:markdown:lift`'s structure with the five
/// linked-note switches on, given only `src=` as knowledge gives it (Choices for the hub, 1).
struct NoteMarkdownLift;

#[async_trait]
impl Endpoint for NoteMarkdownLift {
    async fn invoke(&self, inv: &Invocation<'_>) -> ikigai_core::Result<Representation> {
        let src = inv.inline_str("src")?.to_string();
        let bytes = inv.source(&Iri::parse(src.clone()).unwrap()).await?;
        let text = String::from_utf8(bytes.bytes.to_vec()).unwrap();
        // The logical path is the document's id under the source, decoded: knowledge names a
        // document with its id percent-encoded.
        let id = src.rsplit_once(":id:").map(|(_, p)| p).unwrap_or(&src);
        let path = percent_encoding::percent_decode_str(id)
            .decode_utf8()
            .unwrap()
            .into_owned();
        let doc = ikigai_markdown::DocRef {
            iri: ikigai_store::sparql::NamedNode::new(src.clone()).unwrap(),
            path,
            source: None,
        };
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
        let triples: String = ikigai_markdown::lift(&text, &doc, &profile)
            .iter()
            .map(|q| format!("{} {} {} .\n", q.subject, q.predicate, q.object))
            .collect();
        Ok(Representation::new(
            ReprType::new("application/n-triples"),
            triples.into_bytes(),
        ))
    }

    fn describe(&self) -> Description {
        Description::new("note-markdown-lift")
            .verb(Verb::Source)
            .requires("urn:cap:fs:read:*")
            .output("application/n-triples")
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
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

fn host() -> Host {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = std::env::temp_dir().join(format!("ikigai-note-ingest-{}", std::process::id()));
    let knowledge = dir.join("knowledge");
    copy(&repo.join("sample/vault"), &knowledge.join("vault"));
    copy(&repo.join("pack/note/mapping"), &knowledge.join("mapping"));
    std::fs::create_dir_all(knowledge.join("source")).unwrap();
    for (name, include, lift, mapping) in [
        (
            "vault-md",
            "**/*.md",
            "urn:test:note-markdown-lift",
            "markdown.rq",
        ),
        ("vault-org", "**/*.org", "urn:org:lift", "org.rq"),
    ] {
        std::fs::write(
            knowledge.join(format!("source/{name}.ttl")),
            format!(
                "@prefix knowledge: <https://ikigai-rs.dev/ns/knowledge#> .
<> knowledge:documentBase <urn:knowledge:file:path:vault/> ;
   knowledge:lift <{lift}> ;
   knowledge:mapping <urn:knowledge:file:path:mapping/{mapping}> ;
   knowledge:include \"{include}\" .
"
            ),
        )
        .unwrap();
    }
    std::fs::create_dir_all(dir.join("note/corpus")).unwrap();
    std::fs::write(dir.join("note/corpus/vault.ttl"), CORPUS).unwrap();
    let files = EndpointSpace::new()
        .bind(
            UriTemplate::parse(ikigai_note::FILE_TEMPLATE).unwrap(),
            ikigai_fs::FileEndpoint::new(dir.join("note")).cacheable(),
        )
        .bind(
            UriTemplate::parse(ikigai_knowledge::FILE_TEMPLATE).unwrap(),
            ikigai_fs::FileEndpoint::new(knowledge.clone()).cacheable(),
        )
        .bind(
            UriTemplate::parse("urn:test:note-markdown-lift").unwrap(),
            NoteMarkdownLift,
        );
    let spaces: Vec<Arc<dyn Space>> = vec![
        Arc::new(ikigai_note::space()),
        Arc::new(ikigai_knowledge::space()),
        Arc::new(files),
        Arc::new(ikigai_org::lift::lift_space()),
        Arc::new(ikigai_sparql::space()),
        Arc::new(ikigai_store::space(
            ikigai_store::DurableStore::in_memory().unwrap(),
        )),
    ];
    let kernel = Kernel::new(Arc::new(Fallback::new(spaces)));
    for source in ["vault-md", "vault-org"] {
        let answer = issue(
            &kernel,
            &ikigai_knowledge::source_graph(source),
            Verb::Sink,
            &[],
            &Capability::root(),
        )
        .expect("ingest");
        assert!(
            answer.contains("left out 0:"),
            "every document lifted: {answer}"
        );
    }
    Host { dir, kernel }
}

fn read(h: &Host, iri: &str) -> Result<String, Error> {
    let cap = Capability::scoped([
        format!("urn:cap:fs:read:{}", h.dir.join("note").display()),
        ikigai_store::cap_read_graph(&ikigai_knowledge::source_graph("vault-md")),
        ikigai_store::cap_read_graph(&ikigai_knowledge::source_graph("vault-org")),
    ]);
    issue(&h.kernel, iri, Verb::Source, &[], &cap)
}

#[test]
fn the_vault_ingested_by_knowledge_answers_its_names() {
    let h = host();
    assert_eq!(
        read(&h, "urn:note:page:corpus:vault").unwrap(),
        "urn:note:page:corpus:vault:name:2026-12-30\n\
         urn:note:page:corpus:vault:name:2026-12-31\n\
         urn:note:page:corpus:vault:name:Big%20Idea\n\
         urn:note:page:corpus:vault:name:Garden\n\
         urn:note:page:corpus:vault:name:Home\n\
         urn:note:page:corpus:vault:name:Orchard\n\
         urn:note:page:corpus:vault:name:Seeds\n"
    );
    // A Markdown page's backlinks, across both sources: Big Idea, the journal, and Orchard.
    let back = read(&h, "urn:note:backlink:corpus:vault:name:Home").unwrap();
    assert_eq!(back.lines().count(), 3, "{back}");
    assert!(
        back.contains("Orchard.org") && back.contains("journal/2026-12-31.md"),
        "{back}"
    );
    // A journal day, by knowledge's own document name.
    assert_eq!(
        read(&h, "urn:note:journal:corpus:vault:date:2026-12-30").unwrap(),
        "urn:knowledge:document:source:vault-md:id:journal/2026-12-30.md\n"
    );
    // Tags across both sources.
    assert_eq!(
        read(&h, "urn:note:tag:corpus:vault:name:project").unwrap(),
        "urn:note:page:corpus:vault:name:Big%20Idea\n\
         urn:note:page:corpus:vault:name:Garden\n\
         urn:note:page:corpus:vault:name:Orchard\n"
    );
}
