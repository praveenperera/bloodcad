//! The name that somebody may have meant

/// The candidate with the fewest edits, if it is close enough to be a slip of the pen
///
/// Upper and lower case do not count
pub fn nearest<'a>(
    written: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let low = written.to_lowercase();
    // two letters of four make another word, not a slip
    let long = low.chars().count();
    let most = match long {
        0..=2 => 0,
        3..=5 => 1,
        many => many / 3,
    };
    candidates
        .into_iter()
        .filter_map(|candidate| {
            let other = candidate.to_lowercase();
            let edits = if other == low {
                0
            } else if long == 2 && other.len() == 3 && other.starts_with(&low) {
                // `lo` for `low`
                1
            } else {
                edits(&low, &other, most)?
            };
            Some((edits, candidate))
        })
        .min_by_key(|(edits, _)| *edits)
        .map(|(_, candidate)| candidate)
}

/// Letters to add, drop, change or swap with their neighbor, or none if there are more than `most`. One name inside of the
/// other counts as one edit
fn edits(a: &str, b: &str, most: usize) -> Option<usize> {
    let (a, b): (Vec<char>, Vec<char>) =
        (a.chars().take(64).collect(), b.chars().take(64).collect());
    let within = a.len().min(b.len()) >= 4 && {
        let (long, short) = if a.len() > b.len() {
            (&a, &b)
        } else {
            (&b, &a)
        };
        long.windows(short.len())
            .any(|window| window == short.as_slice())
    };
    if within {
        return Some(1);
    }
    let mut rows = vec![(0..=b.len()).collect::<Vec<_>>()];
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let change = rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut best = change.min(rows[i - 1][j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(rows[i - 2][j - 2] + 1);
            }
            row.push(best);
        }
        rows.push(row);
    }
    Some(rows[a.len()][b.len()]).filter(|edits| *edits <= most && *edits < a.len().max(b.len()))
}
