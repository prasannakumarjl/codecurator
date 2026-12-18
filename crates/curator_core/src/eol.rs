//! Line endings. The passes work on `\n`; a file written with `\r\n` only is converted to `\n` first and its
//! output converted back, so inserted lines get the file's own line ending. Mixed files are left as they are.

/// The file uses `\r\n` for every line break (and has at least one).
pub(crate) fn crlf_only(source: &str) -> bool {
    let crlf = source.matches("\r\n").count();
    crlf > 0 && crlf == source.matches('\n').count()
}

pub(crate) fn to_lf(source: &str) -> String {
    source.replace("\r\n", "\n")
}

pub(crate) fn to_crlf(text: &str) -> String {
    text.replace('\n', "\r\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn detects_crlf_only() {
        assert!(super::crlf_only("a\r\nb\r\n"));
        assert!(!super::crlf_only("a\r\nb\n"));
        assert!(!super::crlf_only("a\nb\n"));
        assert!(!super::crlf_only("a"));
    }
}
