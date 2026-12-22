//! One command line a person or a shell can run, from its words: what the
//! pane's openers type into a new split and what their fallback prints
//! (ADR-073). The line is plain text: a word that could drive a terminal or
//! a shell past its quotes is refused, never cleaned into another word.

use tiles_intent::text::is_unsafe_char;

/// Whether `c` needs no quotes in any shell.
fn bare(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_-./:=+@%,".contains(c)
}

/// `words` as one command line, each quoted where it needs to be; `None`
/// when a word holds a control, bidi or invisible character, or a
/// backslash, which shells read differently inside quotes.
#[must_use]
pub fn line(words: &[String]) -> Option<String> {
    let mut out = String::new();
    for word in words {
        if word.chars().any(|c| is_unsafe_char(c) || c == '\\') {
            return None;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        if !word.is_empty() && word.chars().all(bare) {
            out.push_str(word);
        } else {
            out.push('\'');
            out.push_str(&word.replace('\'', "'\\''"));
            out.push('\'');
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::line;

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn plain_words_stay_bare_and_the_rest_are_quoted() {
        assert_eq!(
            line(&words(&["/opt/tiles", "pane", "a1b2c3", "/dev/pts/7"])).unwrap(),
            "/opt/tiles pane a1b2c3 /dev/pts/7"
        );
        assert_eq!(
            line(&words(&["/My Apps/ti'les", "", "$(id)", "a;b", "~"])).unwrap(),
            r"'/My Apps/ti'\''les' '' '$(id)' 'a;b' '~'"
        );
    }

    #[test]
    fn a_word_that_could_drive_the_terminal_is_refused() {
        for bad in [
            "a\x1b[2J",
            "a\nb",
            "a\u{202e}b",
            "a\u{200b}",
            "a\\",
            "\u{9b}1m",
        ] {
            assert_eq!(line(&words(&["tiles", bad])), None, "{bad:?}");
        }
    }

    #[test]
    fn a_shell_reads_the_words_back() {
        let given = words(&["it's", "a b", "$HOME", "`id`", "x*", "\"q\"", "&&", "é"]);
        let typed = format!("printf '%s\\n' {}", line(&given).unwrap());
        let out = std::process::Command::new("/bin/sh")
            .args(["-c", &typed])
            .output()
            .unwrap();
        let read: Vec<&str> = std::str::from_utf8(&out.stdout).unwrap().lines().collect();
        assert_eq!(read, given);
    }
}
