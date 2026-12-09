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

Status: scaffold. This page describes the design. Nothing is built and nothing is published.

## License

MIT OR Apache-2.0.
