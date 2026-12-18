//! Curator core: parse a file once, classify its statements, reorder them and clean unused imports
//! safely with span edits. See docs/DESIGN.md §5.1 (layout), §7 (safety model), §16 (v0.1 decisions).

pub mod analyze;
pub(crate) mod classes;
pub mod clean;
pub(crate) mod clean_rules;
pub mod colors;
pub mod config;
pub mod curate;
mod eol;
pub mod format;
pub mod imports;
pub(crate) mod inline_styles;
pub(crate) mod layout;
pub mod map;
pub mod module;
#[cfg(feature = "native-packs")]
pub mod native;
pub mod notes;
pub mod options;
pub mod organise;
pub mod outline;
pub mod parse;
pub mod presets;
pub mod report;
pub mod rules;
pub mod sections;
pub mod sfc;
pub(crate) mod split;
pub mod summaries;
pub mod unused;

pub use clean::{Cleaned, clean};
pub use config::{Config, ConfigResolver, Resolved};
pub use curate::{Curated, Passes, curate};
pub use module::{FileKind, file_kind};
pub use notes::{Entry, EntryKind, Extracted, Origin};
pub use options::{
    CleanOptions, ImportGroup, KeepReact, Level, NotesOptions, OnUnsafeMove, Options, Settings,
};
pub use organise::{Organised, organise};
pub use parse::{Language, ParseError, ParseOutcome, parse_check};
pub use report::{Finding, Severity};
pub use sections::Section;
