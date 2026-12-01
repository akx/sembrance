//! A sample crate. It exists to test the formatter.
//!
//! The formatter should split these sentences, keep the code below intact, and
//! leave the list structure alone.
//!
//! ```
//! let x = 1; // A comment in a doctest. Untouched.
//! ```

use std::fmt;

/// Parses the input. Returns an error if it is malformed, which happens when the
/// input contains a byte sequence that is not valid UTF-8 or the header is missing.
///
/// # Errors
///
/// - If the input is empty. This is common.
/// - If the header is missing.
pub fn parse(input: &str) -> Result<(), fmt::Error> {
    // We check for emptiness first. It is the cheapest test, and it catches most
    // problems before we do any real work.
    if input.is_empty() {
        return Err(fmt::Error); // Trailing comment. Not touched.
    }
    // TODO: handle the header. It is not parsed yet.
    // let header = input.lines().next();
    // assert!(header.is_some());
    let s = "// Not a comment. Inside a string.";
    let _ = s;
    /* A block comment. With two sentences.
       And a continuation line. */
    Ok(())
}
