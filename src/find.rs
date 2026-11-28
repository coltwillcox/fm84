//! Text search in the viewer and editor. Both store lines and use (line,
//! character column) positions, so the search does too, leaving each to turn a
//! match into a selection, cursor or scroll.

/// What Ctrl+F looks for. Smart case, as in less and vim: an all-lower-case
/// term matches either case, one with a capital matches exactly - "readme"
/// finds README, "README" only that.
pub struct Needle {
    chars: Vec<char>,
    fold: bool,
    /// A regular expression, smart case too.
    regex: Option<regex::Regex>,
    /// For plain text, the term as a literal regex: it rules out a line far
    /// faster than comparing character by character, which then only runs on
    /// lines it lets through. Its case folding takes in at least what
    /// `fold_char` does.
    quick: Option<regex::Regex>,
}

/// Whether a term has a capital, which makes a search exact. In a regular
/// expression, a letter after a backslash does not count: `\S` and `\W` are
/// classes.
pub fn has_capital(term: &str, regex: bool) -> bool {
    let mut escaped = false;
    term.chars().any(|c| {
        let literal = !escaped && c.is_uppercase();
        escaped = regex && !escaped && c == '\\';
        literal
    })
}

impl Needle {
    /// `term` as text or a regular expression - or an error, in the regex's
    /// words, for an invalid one. None for an empty term.
    pub fn with(term: &str, regex: bool) -> Result<Option<Self>, String> {
        if !regex || term.is_empty() {
            return Ok(Self::new(term));
        }
        let built = regex::RegexBuilder::new(term).case_insensitive(!has_capital(term, true)).size_limit(1 << 24).build().map_err(|e| match e {
            regex::Error::Syntax(said) => t!("Not a regular expression: {why}", why = said.lines().last().unwrap_or(&said).trim_start_matches("error: ")),
            other => t!("Not a regular expression: {why}", why = other),
        })?;
        Ok(Some(Needle {
            chars: Vec::new(),
            fold: false,
            regex: Some(built),
            quick: None,
        }))
    }

    /// The replacement for the match starting `column` characters into `line`:
    /// `with` as is, or for a regular expression with `$1`, `${name}` and so on
    /// filled in. Matched again within the line, not the match alone, so `\B`
    /// or `\b` at its edges see the neighbours.
    pub fn expand(&self, line: &str, column: usize, with: &str) -> String {
        let at = line.char_indices().nth(column).map_or(line.len(), |(byte, _)| byte);
        match &self.regex {
            Some(regex) => match regex.captures_at(line, at) {
                Some(captures) => {
                    let mut out = String::new();
                    captures.expand(with, &mut out);
                    out
                }
                None => with.to_string(),
            },
            None => with.to_string(),
        }
    }

    /// None for an empty term, which would match everywhere.
    pub fn new(term: &str) -> Option<Self> {
        if term.is_empty() {
            return None;
        }
        let fold = !term.chars().any(char::is_uppercase);
        let chars = term.chars().map(|c| if fold { fold_char(c) } else { c }).collect();
        // A replacement character also stands for bytes that are not UTF-8,
        // which a lossy read turns into one: the literal would miss those.
        let quick = (!term.contains(char::REPLACEMENT_CHARACTER)).then(|| regex::RegexBuilder::new(&regex::escape(term)).case_insensitive(fold).build().ok()).flatten();
        Some(Needle { chars, fold, regex: None, quick })
    }

    /// Its length in characters.
    pub fn len(&self) -> usize {
        self.chars.len()
    }

    /// False when `text` cannot hold a match - quickly, for plain text; true
    /// says only that it may.
    pub fn might_match(&self, text: &str) -> bool {
        self.quick.as_ref().is_none_or(|quick| quick.is_match(text))
    }

    /// Every match in `line`, as character ranges, left to right without
    /// overlap - so "aa" in "aaaa" is found twice, as in an editor.
    pub fn find_all(&self, line: &str) -> Vec<(usize, usize)> {
        if let Some(regex) = &self.regex {
            // Byte offsets as characters, counted as matches go. An empty match -
            // `x*` between two letters - is nothing to select or step to.
            let (mut chars, mut bytes) = (0, 0);
            let mut at = |byte: usize| {
                chars += line[bytes..byte].chars().count();
                bytes = byte;
                chars
            };
            return regex.find_iter(line).filter(|found| !found.is_empty()).map(|found| (at(found.start()), at(found.end()))).collect();
        }
        // Most lines hold no match: ruled out without building the folded
        // characters.
        if !self.might_match(line) {
            return Vec::new();
        }
        let haystack: Vec<char> = line.chars().map(|c| if self.fold { fold_char(c) } else { c }).collect();
        let length = self.chars.len();
        let mut found = Vec::new();
        let mut index = 0;
        while index + length <= haystack.len() {
            if haystack[index..index + length] == self.chars[..] {
                found.push((index, index + length));
                index += length;
            } else {
                index += 1;
            }
        }
        found
    }
}

/// Lower case, one character for one. A few lower to two characters (İ to i
/// plus a combining dot); those stay as they are, so a column in the folded
/// line matches the real one.
pub fn fold_char(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(single), None) => single,
        _ => c,
    }
}

/// A match, in characters, and whether reaching it wrapped around.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub wrapped: bool,
}

/// The match nearest `from` in the given direction, wrapping around the text if
/// needed.
///
/// Forward takes the first match at or after `from`, so searching from a
/// match's end finds the next. Backward takes the last match before `from`, so
/// searching from a match's start finds the previous. A sole match is found
/// again either way, marked as wrapped.
pub fn search(needle: &Needle, count: usize, line_at: impl Fn(usize) -> String, from: (usize, usize), forward: bool) -> Option<Found> {
    if count == 0 {
        return None;
    }
    let (from_line, from_col) = (from.0.min(count - 1), from.1);

    for step in 0..=count {
        let (line, wrapped) = if forward {
            ((from_line + step) % count, from_line + step >= count)
        } else {
            ((from_line + count - step) % count, step > from_line)
        };
        let matches = needle.find_all(&line_at(line));
        // The starting line is visited twice: first the part after `from`,
        // finally the part before it.
        let wanted = |&&(start, _): &&(usize, usize)| match (step, forward) {
            (0, true) => start >= from_col,
            (0, false) => start < from_col,
            (last, true) if last == count => start < from_col,
            (last, false) if last == count => start >= from_col,
            _ => true,
        };
        let hit = if forward { matches.iter().find(wanted) } else { matches.iter().rev().find(wanted) };
        if let Some(&(start, end)) = hit {
            return Some(Found { line, start, end, wrapped });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &'static str) -> (usize, impl Fn(usize) -> String) {
        let lines: Vec<&str> = text.lines().collect();
        (lines.len(), move |index| lines[index].to_string())
    }

    #[test]
    fn lower_case_finds_either_case_and_a_capital_finds_only_itself() {
        let needle = Needle::new("readme").unwrap();
        assert_eq!(needle.find_all("README and readme"), [(0, 6), (11, 17)]);
        let needle = Needle::new("README").unwrap();
        assert_eq!(needle.find_all("README and readme"), [(0, 6)]);
        assert!(Needle::new("").is_none());
    }

    /// The quick check lets through every line the full comparison matches,
    /// and rules out one without the term.
    #[test]
    fn the_quick_check_misses_nothing() {
        for (term, line, found) in [
            ("k", "\u{212a}elvin", 1),
            ("stra\u{df}e", "STRA\u{1e9e}E", 1),
            ("x", "\u{130}x", 1),
            ("\u{fffd}", "a\u{fffd}b", 1),
            ("Ab", "ab AB Ab", 1),
            ("ab", "ab AB Ab", 3),
        ] {
            let needle = Needle::new(term).unwrap();
            assert!(needle.might_match(line), "{term} in {line}");
            assert_eq!(needle.find_all(line).len(), found, "{term} in {line}");
        }
        assert!(!Needle::new("needle").unwrap().might_match("a haystack"));
    }

    #[test]
    fn columns_are_characters_not_bytes() {
        let needle = Needle::new("fé").unwrap();
        assert_eq!(needle.find_all("café fé"), [(2, 4), (5, 7)]);
        // A letter lowering to two characters does not shift later columns.
        let needle = Needle::new("x").unwrap();
        assert_eq!(needle.find_all("İx"), [(1, 2)]);
    }

    #[test]
    fn forward_goes_on_from_the_end_of_a_match_and_wraps() {
        let (count, line_at) = lines("one two\ntwo\nthree two");
        let needle = Needle::new("two").unwrap();

        let first = search(&needle, count, &line_at, (0, 0), true).unwrap();
        assert_eq!(first, Found { line: 0, start: 4, end: 7, wrapped: false });
        let second = search(&needle, count, &line_at, (first.line, first.end), true).unwrap();
        assert_eq!(second, Found { line: 1, start: 0, end: 3, wrapped: false });
        let third = search(&needle, count, &line_at, (second.line, second.end), true).unwrap();
        assert_eq!(third, Found { line: 2, start: 6, end: 9, wrapped: false });
        let round = search(&needle, count, &line_at, (third.line, third.end), true).unwrap();
        assert_eq!(round, Found { line: 0, start: 4, end: 7, wrapped: true });
    }

    #[test]
    fn backward_goes_on_from_the_start_of_a_match_and_wraps() {
        let (count, line_at) = lines("one two\ntwo\nthree two");
        let needle = Needle::new("two").unwrap();

        let before = search(&needle, count, &line_at, (1, 0), false).unwrap();
        assert_eq!(before, Found { line: 0, start: 4, end: 7, wrapped: false });
        let round = search(&needle, count, &line_at, (before.line, before.start), false).unwrap();
        assert_eq!(round, Found { line: 2, start: 6, end: 9, wrapped: true });
    }

    #[test]
    fn a_lone_match_is_found_again_and_none_is_none() {
        let (count, line_at) = lines("a\nneedle here\nb");
        let needle = Needle::new("needle").unwrap();
        let only = search(&needle, count, &line_at, (1, 6), true).unwrap();
        assert_eq!(only, Found { line: 1, start: 0, end: 6, wrapped: true });
        let only = search(&needle, count, &line_at, (1, 0), false).unwrap();
        assert_eq!(only, Found { line: 1, start: 0, end: 6, wrapped: true });

        let missing = Needle::new("absent").unwrap();
        assert_eq!(search(&missing, count, &line_at, (0, 0), true), None);
        assert_eq!(search(&missing, 0, |_| String::new(), (0, 0), true), None);
    }

    #[test]
    fn matches_do_not_overlap() {
        let needle = Needle::new("aa").unwrap();
        assert_eq!(needle.find_all("aaaaa"), [(0, 2), (2, 4)]);
        assert_eq!(needle.len(), 2);
    }

    #[test]
    fn a_letter_folds_to_one_lower_case_letter_or_stays() {
        assert_eq!(fold_char('Ä'), 'ä');
        assert_eq!(fold_char('Ж'), 'ж');
        assert_eq!(fold_char('7'), '7');
        // It lowers to two characters.
        assert_eq!(fold_char('İ'), 'İ');
    }

    #[test]
    fn a_start_past_the_last_line_searches_from_the_last() {
        let (count, line_at) = lines(
            "two
one two",
        );
        let needle = Needle::new("two").unwrap();
        let found = search(&needle, count, &line_at, (9, 0), true).unwrap();
        assert_eq!(found, Found { line: 1, start: 4, end: 7, wrapped: false });
    }

    #[test]
    fn backward_from_the_middle_of_a_line_finds_what_is_before_it_there() {
        let (count, line_at) = lines(
            "x
two and two",
        );
        let needle = Needle::new("two").unwrap();
        let found = search(&needle, count, &line_at, (1, 8), false).unwrap();
        assert_eq!(found, Found { line: 1, start: 0, end: 3, wrapped: false });
    }
}
