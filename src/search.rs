pub(crate) fn fold_latin_diacritics(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars().flat_map(char::to_lowercase) {
        let mapped = match ch {
            'a' | 'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ă' | 'ą' | 'ạ' | 'ả' | 'ấ' | 'ầ' | 'ẩ'
            | 'ẫ' | 'ậ' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' => 'a',
            'c' | 'ç' | 'ć' | 'č' => 'c',
            'd' | 'đ' | 'ð' => 'd',
            'e' | 'é' | 'è' | 'ê' | 'ë' | 'ę' | 'ě' | 'ẹ' | 'ẻ' | 'ẽ' | 'ế' | 'ề' | 'ể' | 'ễ'
            | 'ệ' => 'e',
            'i' | 'í' | 'ì' | 'î' | 'ï' | 'ĩ' | 'ị' | 'ỉ' => 'i',
            'l' | 'ł' => 'l',
            'n' | 'ñ' | 'ń' | 'ň' => 'n',
            'o' | 'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' | 'ơ' | 'ọ' | 'ỏ' | 'ố' | 'ồ' | 'ổ' | 'ỗ'
            | 'ộ' | 'ớ' | 'ờ' | 'ở' | 'ỡ' | 'ợ' => 'o',
            'r' | 'ř' => 'r',
            's' | 'ś' | 'š' | 'ş' => 's',
            't' | 'ť' | 'ț' => 't',
            'u' | 'ú' | 'ù' | 'û' | 'ü' | 'ư' | 'ů' | 'ụ' | 'ủ' | 'ũ' | 'ứ' | 'ừ' | 'ử' | 'ữ'
            | 'ự' => 'u',
            'y' | 'ý' | 'ỳ' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
            'z' | 'ź' | 'ż' | 'ž' => 'z',
            'ß' => {
                out.push_str("ss");
                continue;
            }
            other => other,
        };
        out.push(mapped);
    }
    out
}

pub(crate) fn matches_query(query: &str, candidate: &str) -> bool {
    score_query(query, candidate).is_some()
}

pub(crate) fn score_query(query: &str, candidate: &str) -> Option<u32> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(fold_latin_diacritics)
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return Some(0);
    }
    let candidate_lower = fold_latin_diacritics(candidate);
    let words: Vec<&str> = candidate_lower
        .split(|c: char| !c.is_alphanumeric() && c.is_ascii())
        .filter(|w| !w.is_empty())
        .collect();
    let candidate_compact: String = candidate_lower
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    let mut total = 0u32;
    for q in &tokens {
        let q_compact: String = q.chars().filter(|c| c.is_alphanumeric()).collect();
        let q_match = if q_compact.is_empty() {
            q.as_str()
        } else {
            q_compact.as_str()
        };
        let mut best = 0u32;

        for &w in &words {
            if w == q_match {
                best = best.max(100);
            } else if w.starts_with(q_match) {
                best = best.max(85);
            } else if let Some(s) = fuzzy_word_score(q_match, w) {
                best = best.max(s);
            }
        }
        if best < 95 && q_match.len() >= 4 {
            for pair in words.windows(2) {
                let mut joined = String::with_capacity(pair[0].len() + pair[1].len());
                joined.push_str(pair[0]);
                joined.push_str(pair[1]);
                if joined == q_match {
                    best = best.max(95);
                } else if let Some(s) = typo_distance_score(q_match, &joined, false) {
                    best = best.max(s.saturating_sub(5));
                }
            }
        }
        if best < 70
            && (candidate_lower.contains(q.as_str())
                || (!q_compact.is_empty() && candidate_compact.contains(q_compact.as_str())))
        {
            best = best.max(70);
        }
        if best == 0 {
            return None;
        }
        total += best;
    }
    Some(total)
}

pub(crate) fn typo_distance_score(query: &str, word: &str, allow_prefix: bool) -> Option<u32> {
    if !query.is_ascii() || !word.is_ascii() {
        return None;
    }
    let q = query.as_bytes();
    let w = word.as_bytes();
    let max_dist = match q.len() {
        4..=7 => 1,
        8.. => 2,
        _ => return None,
    };
    if q.len().abs_diff(w.len()) <= max_dist {
        let dist = damerau_levenshtein(q, w);
        if dist == 1 {
            return Some(60);
        }
        if dist == 2 && max_dist >= 2 {
            return Some(42);
        }
    }
    if allow_prefix
        && q.len() >= 4
        && w.len() > q.len()
        && damerau_levenshtein(q, &w[..q.len()]) <= 1
    {
        return Some(48);
    }
    None
}

pub(crate) fn fuzzy_word_score(query: &str, word: &str) -> Option<u32> {
    if let Some(s) = typo_distance_score(query, word, true) {
        return Some(s);
    }
    if !query.is_ascii() || !word.is_ascii() {
        return None;
    }
    let q = query.as_bytes();
    let w = word.as_bytes();
    // Single-word subsequence only (e.g. "fcam" -> "freecam"), requiring >= 50% coverage so
    // distant unrelated words cannot match accidentally.
    if q.len() >= 3
        && q.len() * 2 >= w.len()
        && q[0] == w.first().copied().unwrap_or_default()
        && is_subsequence(q, w)
    {
        return Some(30);
    }
    None
}

fn is_subsequence(needle: &[u8], haystack: &[u8]) -> bool {
    let mut i = 0;
    for &b in haystack {
        if i < needle.len() && b == needle[i] {
            i += 1;
        }
    }
    i == needle.len()
}

pub(crate) fn damerau_levenshtein(a: &[u8], b: &[u8]) -> usize {
    let n = b.len();
    let mut prev_prev = vec![0usize; n + 1];
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for (i, &ca) in a.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            let mut best = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
            if i > 0 && j > 0 && ca == b[j - 1] && a[i - 1] == cb {
                best = best.min(prev_prev[j - 1] + 1);
            }
            curr[j + 1] = best;
        }
        std::mem::swap(&mut prev_prev, &mut prev);
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}
