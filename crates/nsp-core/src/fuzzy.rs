//! Subsequence matcher for finding commands and files.

#[derive(Debug, Clone, PartialEq)]
pub struct FuzzyMatch {
    /// Higher is better.
    pub score: f32,
    /// Matched positions, counted in characters.
    pub indices: Vec<usize>,
}

/// Returns `None` when `query` is not a subsequence of `text`.
pub fn fuzzy_match(query: &str, text: &str) -> Option<FuzzyMatch> {
    // One lowercase character per original character keeps the indices valid.
    let fold = |c: char| c.to_lowercase().next().unwrap_or(c);
    let mut wanted = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(fold)
        .peekable();
    let mut score = 0.0;
    let mut indices: Vec<usize> = Vec::new();
    if wanted.peek().is_none() {
        return Some(FuzzyMatch { score, indices });
    }
    let mut before = ' ';
    let mut len = 0;
    for (i, c) in text.chars().map(fold).enumerate() {
        len = i + 1;
        if wanted.peek() == Some(&c) {
            wanted.next();
            let consecutive = indices.last().is_some_and(|&p| p + 1 == i);
            score += if consecutive { 8.0 } else { 1.0 };
            if matches!(before, ' ' | '-' | ':' | '/' | '_' | '.') {
                score += 6.0;
            }
            indices.push(i);
        }
        before = c;
    }
    if wanted.peek().is_some() {
        return None;
    }
    score -= indices[0] as f32 * 0.1 + len as f32 * 0.02;
    Some(FuzzyMatch { score, indices })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_subsequences() {
        assert_eq!(fuzzy_match("", "anything").unwrap().score, 0.0);
        assert_eq!(fuzzy_match("cmd", "Command").unwrap().indices, [0, 2, 6]);
        assert_eq!(fuzzy_match("CMD", "command").unwrap().indices.len(), 3);
        assert_eq!(fuzzy_match("xyz", "Command"), None);
        assert!(fuzzy_match("tog side", "Toggle Sidebar").is_some());
    }

    #[test]
    fn prefers_prefixes() {
        let prefix = fuzzy_match("com", "command palette").unwrap().score;
        let scattered = fuzzy_match("com", "cycle open mode").unwrap().score;
        assert!(prefix > scattered);
    }
}
