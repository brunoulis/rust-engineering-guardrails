//! A tiny port checked against the original's recorded behavior (`cases.jsonl`), with one
//! intended difference listed in `known-diffs.jsonl`.

#![forbid(unsafe_code)]

/// Words separated by whitespace. The original split on ASCII whitespace only, so it read
/// `a\u{a0}b` (no-break space) as one word; this port deliberately splits on all Unicode
/// whitespace, a difference the user approved and `known-diffs.jsonl` records.
pub fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

/// A level from 0 to 9, with the original's error messages kept exactly.
pub fn parse_level(text: &str) -> Result<u8, String> {
    match text.trim().parse::<u8>() {
        Ok(level) if level <= 9 => Ok(level),
        Ok(level) => Err(format!("ValueError: level out of range: {level}")),
        Err(_) => Err(format!("ValueError: invalid level: {text}")),
    }
}

/// Stage 1 of `slugify`: split on whitespace.
pub fn words(title: &str) -> Vec<String> {
    title.split_whitespace().map(String::from).collect()
}

/// Stage 2 of `slugify`: lowercase each word.
pub fn lower(words: &[String]) -> Vec<String> {
    words.iter().map(|w| w.to_lowercase()).collect()
}

/// Stage 3 of `slugify`: join the words with `-`.
pub fn slug(words: &[String]) -> String {
    words.join("-")
}

/// A URL slug for a title, built from the three stages above so a differential test can
/// compare each stage and name the first one that diverges.
pub fn slugify(title: &str) -> String {
    slug(&lower(&words(title)))
}
