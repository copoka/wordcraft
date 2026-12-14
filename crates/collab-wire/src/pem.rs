//! PEM blocks: the certificates and the key a TLS listener is set up from.
//!
//! A deployment already keeps its material in PEM, so both halves read it here rather than each
//! carrying a parser of its own. [`blocks`] returns the DER bytes between one label's markers and
//! nothing else: it does not decide what a certificate means, and the private key it returns is the
//! caller's to keep out of logs.

/// The DER bytes of every `label` block in `text`, in file order.
///
/// A file with no such block answers an empty vector; a block that is opened and never closed, or
/// whose body is not base64, is an error because a silently skipped certificate is a deployment that
/// looks configured and does not work.
pub fn blocks(text: &str, label: &str) -> Result<Vec<Vec<u8>>, String> {
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let mut found = Vec::new();
    let mut body: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        match body.as_mut() {
            None => {
                if line == begin {
                    body = Some(String::new());
                }
            }
            Some(bytes) => {
                if line == end {
                    let encoded = std::mem::take(bytes);
                    found.push(base64_decode(&encoded).map_err(|error| format!("a {label} block is not base64: {error}"))?);
                    body = None;
                } else {
                    bytes.push_str(line);
                }
            }
        }
    }
    if body.is_some() {
        return Err(format!("a {label} block is never closed"));
    }
    Ok(found)
}

fn base64_decode(encoded: &str) -> Result<Vec<u8>, String> {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.decode(encoded.as_bytes()).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::blocks;

    #[test]
    fn a_block_is_the_bytes_between_its_markers() {
        // "cert" is not a label this crate uses; the reader is about markers, not meanings.
        let text = "noise\n-----BEGIN THING-----\naGVsbG8=\n-----END THING-----\nmore noise\n";
        assert_eq!(blocks(text, "THING").as_deref(), Ok(&[b"hello".to_vec()][..]));
    }

    #[test]
    fn an_unclosed_or_malformed_block_is_an_error() {
        assert!(blocks("-----BEGIN THING-----\naGVsbG8=\n", "THING").is_err());
        assert!(blocks("-----BEGIN THING-----\nnot base64 !!\n-----END THING-----\n", "THING").is_err());
        assert_eq!(blocks("nothing here\n", "THING").as_deref(), Ok(&[][..]));
    }
}
