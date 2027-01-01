//! A saved dashboard's bytes (ADR-198) through
//! `tiles_intent::document::Document::read`, the strict reader behind
//! `tiles pane <file>`, and the same bytes as a chart call through
//! `Document::from_call`, the writer behind `tiles pane --save`. No panic;
//! a refusal's text never carries a character that can drive a terminal or
//! hide text; a document read is written so it reads back as itself, and
//! the call it draws saves as the same cards; and whatever the writer
//! makes, the reader takes back.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tiles_intent::document::{Document, MAX_DOCUMENT_BYTES};
use tiles_intent::text::is_unsafe_char;

const ID: &str = "0123456789abcdef0123456789abcdef";

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    match Document::read(text) {
        Err(e) => {
            let words = e.to_string();
            assert!(!words.chars().any(is_unsafe_char), "{words:?}");
        }
        Ok(doc) => {
            // A file near the size limit, written indented, may be over it;
            // the pane refuses to save that.
            let written = doc.to_json();
            if written.len() <= MAX_DOCUMENT_BYTES {
                let again =
                    Document::read(&written).expect("a document read is written so it reads again");
                assert_eq!(again, doc);
            }
            let call = Document::from_call(&doc.to_call(), &doc.id)
                .expect("the call a document draws saves again");
            assert_eq!(
                call.to_call(),
                doc.to_call(),
                "the same cards in the same rows"
            );
        }
    }
    if let Ok(saved) = Document::from_call(text, ID) {
        let written = saved.to_json();
        if written.len() <= MAX_DOCUMENT_BYTES {
            let back =
                Document::read(&written).expect("the writer writes only what the reader takes");
            assert_eq!(back, saved);
        }
    }
});
