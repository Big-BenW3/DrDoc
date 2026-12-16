//! Pass A — lossless structural compression (FR-1.1).
//!
//! Re-compresses every compressible stream with Flate, prunes objects that
//! are no longer referenced, deletes zero-length streams, and renumbers the
//! surviving objects so the file has no gaps. Document content, page order,
//! and embedded raster data are untouched, so this pass is always safe.

use lopdf::Document;

use crate::error::Result;
use crate::progress::{CancellationToken, ProgressSink};

/// Run the structural pass in place on `doc`.
pub fn structural_pass(
    doc: &mut Document,
    token: &CancellationToken,
    progress: &dyn ProgressSink,
) -> Result<()> {
    token.check()?;
    progress.on_progress(0, 0, "Optimizing document structure");
    doc.compress();
    token.check()?;
    // Objects that nothing references any more (e.g. after page edits).
    doc.prune_objects();
    doc.delete_zero_length_streams();
    doc.renumber_objects();
    token.check()?;
    progress.on_progress(0, 0, "Document structure optimized");
    Ok(())
}
