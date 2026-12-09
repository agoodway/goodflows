//! Three-way line merge of a change's text files, and the conflict
//! markers `change push` refuses.
//!
//! Lines are matched with Myers' diff against the base on each side. A
//! region only one side changed takes that side; a region both sides
//! changed the same way takes it once; a region both sides changed
//! differently is merged line by line when all three have the same number
//! of lines and no line changed on both sides, and is otherwise written
//! between conflict markers.

/// The local side's marker label.
const LOCAL: &str = "local";
/// Edits beyond which the diff of one side gives up matching lines in the
/// changed middle, so a rewritten file conflicts as a whole.
const MAX_EDITS: usize = 2000;

pub struct Merged {
    pub text: String,
    pub conflicted: bool,
}

/// Merges `local` and `latest`, both edited from `base`. `label` names the
/// latest side on its `>>>>>>> ` marker line.
pub fn merge(base: &str, local: &str, latest: &str, label: &str) -> Merged {
    let o = lines(base);
    let a = lines(local);
    let b = lines(latest);
    let ma = matched(&o, &a);
    let mb = matched(&o, &b);
    let mut out = String::new();
    let mut conflicted = false;
    let (mut i, mut ia, mut ib) = (0, 0, 0);
    loop {
        if i < o.len() && ma[i] == Some(ia) && mb[i] == Some(ib) {
            out.push_str(o[i]);
            i += 1;
            ia += 1;
            ib += 1;
            continue;
        }
        let mut k = i;
        while k < o.len() && !(ma[k].is_some() && mb[k].is_some()) {
            k += 1;
        }
        let (ea, eb) = match (ma.get(k).copied().flatten(), mb.get(k).copied().flatten()) {
            (Some(ea), Some(eb)) => (ea, eb),
            _ => (a.len(), b.len()),
        };
        if k == i && ea == ia && eb == ib {
            break;
        }
        conflicted |= resolve(&o[i..k], &a[ia..ea], &b[ib..eb], label, &mut out);
        (i, ia, ib) = (k, ea, eb);
    }
    Merged {
        text: out,
        conflicted,
    }
}

/// Whether a line of `text` is a conflict marker: one starting `<<<<<<< `
/// or `>>>>>>> `, or one that is exactly `=======`.
pub fn has_markers(text: &str) -> bool {
    text.lines().any(|line| {
        line.starts_with("<<<<<<< ") || line.starts_with(">>>>>>> ") || line == "======="
    })
}

fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// Writes the merge of one unstable region; true when it conflicted.
fn resolve(o: &[&str], a: &[&str], b: &[&str], label: &str, out: &mut String) -> bool {
    if a == o {
        out.extend(b.iter().copied());
    } else if b == o || a == b {
        out.extend(a.iter().copied());
    } else if a.len() == o.len()
        && b.len() == o.len()
        && (0..o.len()).all(|j| a[j] == o[j] || b[j] == o[j] || a[j] == b[j])
    {
        // Different lines of the same block changed on each side.
        for j in 0..o.len() {
            out.push_str(if a[j] == o[j] { b[j] } else { a[j] });
        }
    } else {
        out.push_str(&format!("<<<<<<< {LOCAL}\n"));
        side(a, out);
        out.push_str("=======\n");
        side(b, out);
        out.push_str(&format!(">>>>>>> {label}\n"));
        return true;
    }
    false
}

/// One side of a conflict, ending in a newline so the next marker starts
/// its own line.
fn side(lines: &[&str], out: &mut String) {
    for line in lines {
        out.push_str(line);
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
}

/// For each line of `o`, the line of `x` it is matched with, if any.
/// Matches are increasing on both sides.
fn matched(o: &[&str], x: &[&str]) -> Vec<Option<usize>> {
    let mut out = vec![None; o.len()];
    let prefix = o.iter().zip(x).take_while(|(p, q)| p == q).count();
    let suffix = o[prefix..]
        .iter()
        .rev()
        .zip(x[prefix..].iter().rev())
        .take_while(|(p, q)| p == q)
        .count();
    for (i, slot) in out.iter_mut().enumerate().take(prefix) {
        *slot = Some(i);
    }
    for j in 0..suffix {
        out[o.len() - 1 - j] = Some(x.len() - 1 - j);
    }
    let (om, xm) = (&o[prefix..o.len() - suffix], &x[prefix..x.len() - suffix]);
    for (i, j) in myers(om, xm) {
        out[prefix + i] = Some(prefix + j);
    }
    out
}

/// The matched line pairs of a shortest edit script from `a` to `b`, in
/// order; none when it needs more than [`MAX_EDITS`] edits.
fn myers(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = (n + m) as usize;
    let offset = max as isize + 1;
    let mut v = vec![0isize; 2 * max + 3];
    // The furthest x of each diagonal k in -d..=d before step d.
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let at = |v: &[isize], k: isize| v[(k + offset) as usize];
    let mut done = false;
    for d in 0..=(max.min(MAX_EDITS) as isize) {
        trace.push((-d..=d).map(|k| at(&v, k)).collect());
        let mut k = -d;
        while k <= d {
            let mut x = if k == -d || (k != d && at(&v, k - 1) < at(&v, k + 1)) {
                at(&v, k + 1)
            } else {
                at(&v, k - 1) + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[(k + offset) as usize] = x;
            if x >= n && y >= m {
                done = true;
                break;
            }
            k += 2;
        }
        if done {
            break;
        }
    }
    if !done {
        return Vec::new();
    }
    let mut pairs = Vec::new();
    let (mut x, mut y) = (n, m);
    for (d, snapshot) in trace.iter().enumerate().rev() {
        let d = d as isize;
        let get = |k: isize| snapshot[(k + d) as usize];
        let (px, py) = if d == 0 {
            (0, 0)
        } else {
            let k = x - y;
            let pk = if k == -d || (k != d && get(k - 1) < get(k + 1)) {
                k + 1
            } else {
                k - 1
            };
            (get(pk), get(pk) - pk)
        };
        while x > px && y > py {
            x -= 1;
            y -= 1;
            pairs.push((x as usize, y as usize));
        }
        (x, y) = (px, py);
    }
    pairs.reverse();
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "a\nb\nc\nd\ne\nf\ng\n";

    #[test]
    fn edits_to_different_lines_merge_cleanly() {
        let local = "a\nB\nc\nd\ne\nf\ng\n";
        let latest = "a\nb\nc\nd\ne\nF\ng\n";
        let merged = merge(BASE, local, latest, "version 2");
        assert!(!merged.conflicted);
        assert_eq!(merged.text, "a\nB\nc\nd\ne\nF\ng\n");
        // Adjacent lines too.
        let merged = merge(BASE, "a\nB\nc\nd\ne\nf\ng\n", "a\nb\nC\nd\ne\nf\ng\n", "v");
        assert!(!merged.conflicted);
        assert_eq!(merged.text, "a\nB\nC\nd\ne\nf\ng\n");
    }

    #[test]
    fn insertions_and_deletions_on_each_side_merge() {
        let local = "a\nb\nnew\nc\nd\ne\nf\ng\n";
        let latest = "a\nb\nc\nd\nf\ng\n";
        let merged = merge(BASE, local, latest, "v");
        assert!(!merged.conflicted);
        assert_eq!(merged.text, "a\nb\nnew\nc\nd\nf\ng\n");
        let same = merge(BASE, local, local, "v");
        assert_eq!(same.text, local);
    }

    #[test]
    fn edits_to_the_same_line_conflict_with_markers() {
        let merged = merge(
            BASE,
            "a\nb\nlocal\nd\ne\nf\ng\n",
            "a\nb\nserver\nd\ne\nf\ng\n",
            "version 4",
        );
        assert!(merged.conflicted);
        assert_eq!(
            merged.text,
            "a\nb\n<<<<<<< local\nlocal\n=======\nserver\n>>>>>>> version 4\nd\ne\nf\ng\n"
        );
        assert!(has_markers(&merged.text));
    }

    #[test]
    fn a_file_added_on_both_sides_merges_against_an_empty_base() {
        let merged = merge("", "x\ny\n", "x\ny\n", "v");
        assert!(!merged.conflicted);
        assert_eq!(merged.text, "x\ny\n");
        let merged = merge("", "x", "y", "v");
        assert!(merged.conflicted);
        assert_eq!(merged.text, "<<<<<<< local\nx\n=======\ny\n>>>>>>> v\n");
    }

    #[test]
    fn markers_are_whole_marker_lines() {
        for text in ["<<<<<<< a\n", "x\n>>>>>>> b\n", "=======\n", "=======\r\n"] {
            assert!(has_markers(text), "{text:?}");
        }
        for text in [
            "<<<<<<<\n",
            "========\n",
            " =======\n",
            "a <<<<<<< b\n",
            ">>>>>>>x\n",
        ] {
            assert!(!has_markers(text), "{text:?}");
        }
    }

    #[test]
    fn long_files_with_scattered_edits_merge() {
        let base: String = (0..3000).map(|i| format!("line {i}\n")).collect();
        let local = base
            .replace("line 10\n", "ten\n")
            .replace("line 2000\n", "two thousand\n");
        let latest = base.replace("line 1500\n", "fifteen hundred\n");
        let merged = merge(&base, &local, &latest, "v");
        assert!(!merged.conflicted);
        assert_eq!(
            merged.text,
            local.replace("line 1500\n", "fifteen hundred\n")
        );
    }
}
