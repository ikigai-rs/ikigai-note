//! Linked notes as resources, under `urn:note:`.
//!
//! A scaffold. This crate will name what a person who keeps notes expects (a page, a block, a
//! journal page, a tag, a search, an annotation) as alias rules and compositions over the
//! documents and passages a knowledge graph already holds, and will carry the few writes a
//! composition cannot be: capturing a block, editing one block of a file at the revision it was
//! read at, and renaming a page with every link to it. It parses no format and reaches no file,
//! socket or process of its own: a host mounts it and binds what it reads.
#![forbid(unsafe_code)]
