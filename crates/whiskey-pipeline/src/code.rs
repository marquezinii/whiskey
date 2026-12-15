//! Rust sources reduced to their code, for the keys of what one build of the
//! layer made and the next may take as its own: translated shaders
//! (`whiskey-gpu` `shader_cache::build`) and the names of the pipelines'
//! blobs (`pipeline::blobs`). Hashed as written, a comment reworded or a line
//! wrapped in the translator made every player translate every shader again
//! at the next start (the fork larp-amd, 3be4257: "some 24,000 at
//! 4.4-test, about 5 minutes" for a comment edit), though the translations
//! came out the same.
//!
//! What is dropped cannot change what the compiler makes of the file:
//! comments (doc comments too), and the layout between tokens, each run of
//! it read as one space (a space can part two tokens, `& &x` from `&&x`, so
//! it is kept as one). Windows line endings read as Unix ones, as the
//! compiler reads them. Literals are kept whole: what looks like a comment
//! inside a string is code. A token can still be spelled two ways (`a+b`
//! and `a + b`): such a change makes a new key, which costs time, never a
//! wrong translation.

/// `source` with its comments dropped and each run of layout between
/// tokens made one space ([module docs](self)).
pub fn code_only(source: &str) -> String {
    let s: Vec<char> = source.replace("\r\n", "\n").chars().collect();
    let mut out = String::with_capacity(source.len());
    let mut i = 0;
    // Layout or a comment since the last token.
    let mut gap = false;
    while i < s.len() {
        let c = s[i];
        if c.is_whitespace() {
            gap = true;
            i += 1;
            continue;
        }
        if c == '/' && s.get(i + 1) == Some(&'/') {
            while i < s.len() && s[i] != '\n' {
                i += 1;
            }
            gap = true;
            continue;
        }
        if c == '/' && s.get(i + 1) == Some(&'*') {
            // Block comments nest.
            let mut depth = 1;
            i += 2;
            while i < s.len() && depth > 0 {
                if s[i] == '/' && s.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if s[i] == '*' && s.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            gap = true;
            continue;
        }
        if gap && !out.is_empty() {
            out.push(' ');
        }
        gap = false;
        // A prefixed literal (`b"`, `r#"`, `br"`, `c"`, `b'`) begins only
        // where a token does, not inside an identifier.
        let token_start = i == 0 || !is_ident(s[i - 1]);
        if (token_start || c == '"' || c == '\'')
            && let Some(end) = literal_end(&s, i)
        {
            out.extend(&s[i..end]);
            i = end;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Feeds `source`'s code ([`code_only`]) to `hash`, behind its length.
pub fn hash_code(hash: &mut blake3::Hasher, source: &str) {
    let code = code_only(source);
    hash.update(&(code.len() as u64).to_le_bytes());
    hash.update(code.as_bytes());
}

fn is_ident(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

/// Where the literal that begins at `i` ends (one past it): a string, raw or
/// not, with its prefix, or a character; `None` if none begins there (an
/// identifier such as `b` or `r#type`, a lifetime or a label).
fn literal_end(s: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    if matches!(s.get(j), Some('b' | 'c')) {
        j += 1;
    }
    if s.get(j) == Some(&'r') {
        j += 1;
        let mut hashes = 0;
        while s.get(j) == Some(&'#') {
            hashes += 1;
            j += 1;
        }
        if s.get(j) != Some(&'"') {
            return None;
        }
        j += 1;
        // A raw string ends at a quote with as many hashes after it.
        while j < s.len() {
            if s[j] == '"' && (1..=hashes).all(|k| s.get(j + k) == Some(&'#')) {
                return Some(j + 1 + hashes);
            }
            j += 1;
        }
        return Some(s.len());
    }
    match s.get(j) {
        Some('"') => {
            j += 1;
            while j < s.len() {
                match s[j] {
                    '\\' => j += 2,
                    '"' => return Some(j + 1),
                    _ => j += 1,
                }
            }
            Some(s.len())
        }
        Some('\'') => {
            if s.get(j + 1) == Some(&'\\') {
                // An escape: past the escaped character to the closing quote.
                let mut k = j + 3;
                while k < s.len() && s[k] != '\'' && s[k] != '\n' {
                    k += 1;
                }
                Some((k + 1).min(s.len()))
            } else if s.get(j + 2) == Some(&'\'') {
                Some(j + 3)
            } else {
                // `'a` with no quote after the character: a lifetime or a label.
                None
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::code_only;

    #[test]
    fn comments_and_layout_do_not_change_the_code() {
        let a = "/// What it is.\nfn f(x: u32) -> u32 {\n    // why\n    x + 1 /* inline */\n}\n";
        let b = "//! A module.\nfn f(x: u32)\n    -> u32 { x + 1 }   // said otherwise\n";
        assert_eq!(code_only(a), code_only(b));
        assert_eq!(code_only(a), "fn f(x: u32) -> u32 { x + 1 }");
    }

    #[test]
    fn a_change_of_code_changes_it() {
        assert_ne!(
            code_only("fn f(x: u32) -> u32 { x + 1 }"),
            code_only("fn f(x: u32) -> u32 { x + 2 }")
        );
        assert_ne!(
            code_only("a & &b"),
            code_only("a && b"),
            "a space between tokens is kept"
        );
    }

    #[test]
    fn what_looks_like_a_comment_inside_a_string_is_code() {
        let a = code_only("let s = \"a // b\"; // c\n");
        assert_eq!(a, "let s = \"a // b\";");
        assert_ne!(a, code_only("let s = \"a // x\";"));
        assert_ne!(
            code_only("let s = \"/* a */\";"),
            code_only("let s = \"/* b */\";")
        );
        assert_eq!(
            code_only("let s = \"a \\\" // b\";"),
            "let s = \"a \\\" // b\";",
            "an escaped quote ends no string"
        );
        assert_ne!(
            code_only("let s = \"a\n  b\";"),
            code_only("let s = \"a\n b\";"),
            "layout inside a string is kept"
        );
    }

    #[test]
    fn raw_strings_end_only_at_their_own_hashes() {
        let a = code_only("let s = r#\"x \" // y\"#; // z\n");
        assert_eq!(a, "let s = r#\"x \" // y\"#;");
        assert_eq!(code_only("let s = br\"//\";"), "let s = br\"//\";");
        assert_eq!(
            code_only("let r#type = 1; // c"),
            "let r#type = 1;",
            "a raw identifier is no string"
        );
    }

    #[test]
    fn a_quote_in_a_char_literal_starts_no_string() {
        assert_eq!(
            code_only("let q = '\"'; // \"\nlet s = 1;"),
            "let q = '\"'; let s = 1;"
        );
        assert_eq!(code_only("let q = '\\''; // c"), "let q = '\\'';");
        assert_eq!(code_only("let q = b'/'; // c"), "let q = b'/';");
    }

    #[test]
    fn lifetimes_are_no_char_literals() {
        let a = code_only("fn f<'a>(x: &'a str) -> &'a str { x } // c\n'outer: loop {}");
        assert_eq!(a, "fn f<'a>(x: &'a str) -> &'a str { x } 'outer: loop {}");
    }

    #[test]
    fn windows_line_endings_read_as_unix_ones() {
        assert_eq!(
            code_only("let s = \"a\r\nb\";\r\n// c\r\n"),
            code_only("let s = \"a\nb\";\n")
        );
    }

    #[test]
    fn nested_block_comments_end_at_their_own_end() {
        assert_eq!(code_only("a /* b /* c */ d */ e"), "a e");
    }
}
