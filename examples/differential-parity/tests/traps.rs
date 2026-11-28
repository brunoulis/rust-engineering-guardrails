//! Inputs that usually break ports of text and number code. Each case pins what this port
//! does, so a change of behavior on a trap is a visible decision, never an accident. Before
//! porting, record the original on the same inputs (they belong in `cases.jsonl` too).

use differential_parity::{count_words, parse_level};
use proptest::prelude::*;

#[test]
fn text_traps() {
    let cases = [
        ("İstanbul", 1),      // Turkish dotted capital I: case mapping differs by locale
        ("\u{212A}elvin", 1), // Kelvin sign, which lowercases to an ASCII k
        ("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467} family", 2), // zero-width joiners inside one emoji
        ("a\u{200B}b", 1),            // zero-width space is not whitespace
        ("a\u{3000}b", 2),            // ideographic space is
        ("a\u{a0}b", 2),              // no-break space: the listed known difference
        ("tab\tand\nnewline\r\n", 3), // every ASCII whitespace kind
        ("", 0),
    ];
    for (input, words) in cases {
        assert_eq!(count_words(input), words, "{input:?}");
    }
}

#[test]
fn number_traps() {
    let cases: [(&str, Result<u8, &str>); 9] = [
        ("+3", Ok(3)),                                // Rust accepts a leading plus
        ("-0", Err("ValueError: invalid level: -0")), // negative zero
        ("٣", Err("ValueError: invalid level: ٣")),   // Arabic-Indic digit three
        ("３", Err("ValueError: invalid level: ３")), // full-width digit three
        ("NaN", Err("ValueError: invalid level: NaN")),
        ("1e1", Err("ValueError: invalid level: 1e1")),
        ("256", Err("ValueError: invalid level: 256")), // above u8, not just above 9
        (
            "99999999999999999999",
            Err("ValueError: invalid level: 99999999999999999999"),
        ),
        ("10", Err("ValueError: level out of range: 10")),
    ];
    for (input, expected) in cases {
        assert_eq!(
            parse_level(input),
            expected.map_err(String::from),
            "{input:?}"
        );
    }
}

proptest! {
    #[test]
    fn levels_are_always_in_range(text in ".*") {
        // Any input either fails with the original's message or yields 0..=9, never a panic.
        match parse_level(&text) {
            Ok(level) => prop_assert!(level <= 9),
            Err(e) => prop_assert!(e.starts_with("ValueError: ")),
        }
    }

    #[test]
    fn joining_with_a_space_adds_the_word_counts(a in r"\PC*", b in r"\PC*") {
        prop_assert_eq!(count_words(&format!("{a} {b}")), count_words(&a) + count_words(&b));
    }
}
