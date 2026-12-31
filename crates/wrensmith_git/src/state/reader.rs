// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;

use super::{Apart, Change, ChangedFile, Conflict, FileKind, InIndex, Upstream};
use crate::names::{BranchName, CommitId, RepoPath};

/// The answer of `git status --porcelain=v2 -z --branch`.
///
/// <https://git-scm.com/docs/git-status#_porcelain_format_version_2>
#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct Answer {
    pub(crate) last: Option<CommitId>,
    pub(crate) branch: Option<BranchName>,
    pub(crate) upstream: Option<Upstream>,
    pub(crate) files: Vec<ChangedFile>,
    pub(crate) repositories: Vec<RepoPath>,
    pub(crate) ignored: Vec<RepoPath>,
}

/// Reads the answer, or returns nothing when it has another form. Unknown headers are passed over, as the
/// documentation asks.
pub(crate) fn read(bytes: &[u8]) -> Option<Answer> {
    let mut answer = Answer::default();
    let mut files: BTreeMap<RepoPath, ChangedFile> = BTreeMap::new();
    let mut unknown = Vec::new();
    let mut parts = bytes.split(|byte| *byte == 0);
    while let Some(part) = parts.next() {
        let Some((kind, rest)) = part.split_first() else {
            // Behind the last zero there is nothing.
            return parts.next().is_none().then(|| {
                add_unknown(&mut answer, &mut files, unknown);
                answer.files = files.into_values().collect();
                answer
            });
        };
        let rest = rest.strip_prefix(b" ")?;
        match kind {
            b'#' => header(&mut answer, rest),
            b'1' | b'2' => {
                let from = if *kind == b'2' {
                    Some(RepoPath::from_git(parts.next()?))
                } else {
                    None
                };
                for file in tracked(rest, from)? {
                    files.insert(file.path.clone(), file);
                }
            }
            b'u' => {
                let file = conflict(rest)?;
                files.insert(file.path.clone(), file);
            }
            b'?' => unknown.push(rest),
            // A folder has a slash at its end.
            b'!' => {
                let path = rest.strip_suffix(b"/").unwrap_or(rest);
                answer.ignored.push(RepoPath::from_git(path));
            }
            _ => return None,
        }
    }
    None
}

fn header(answer: &mut Answer, line: &[u8]) {
    let line = String::from_utf8_lossy(line);
    let (name, value) = line.split_once(' ').unwrap_or((&line, ""));
    match name {
        "branch.oid" => answer.last = CommitId::read(value),
        "branch.head" => answer.branch = Some(BranchName::from_git(value)),
        "branch.upstream" => {
            answer.upstream = Some(Upstream {
                name: value.into(),
                apart: None,
            });
        }
        "branch.ab" => {
            if let (Some(upstream), Some((ahead, behind))) =
                (&mut answer.upstream, value.split_once(' '))
            {
                let count = |text: &str, sign| text.strip_prefix(sign)?.parse().ok();
                upstream.apart = count(ahead, '+')
                    .zip(count(behind, '-'))
                    .map(|(ahead, behind)| Apart { ahead, behind });
            }
        }
        _ => {}
    }
}

/// Takes the next field, up to a space.
fn field<'a>(rest: &mut &'a [u8]) -> Option<&'a str> {
    let end = rest.iter().position(|byte| *byte == b' ')?;
    let (field, behind) = rest.split_at_checked(end)?;
    *rest = behind.strip_prefix(b" ")?;
    std::str::from_utf8(field).ok()
}

/// Reads an entry of kind 1 or 2. One with a file that moved and then went away is two.
fn tracked(mut rest: &[u8], from: Option<RepoPath>) -> Option<Vec<ChangedFile>> {
    let rest = &mut rest;
    let mut signs = field(rest)?.chars();
    let (index, disk) = (signs.next()?, signs.next()?);
    let _submodule = field(rest)?;
    let kinds = [field(rest)?, field(rest)?, field(rest)?].map(FileKind::read);
    let [kind_before, kind_in_index, kind_now] = kinds;
    let before = CommitId::read(field(rest)?)?;
    let _in_index = field(rest)?;
    if from.is_some() {
        let _score = field(rest)?;
    }
    if rest.is_empty() {
        return None;
    }
    let path = RepoPath::from_git(rest);
    let before = (!before.is_nothing()).then_some(before);
    let kind = kind_now.or(kind_in_index).or(kind_before)?;
    let in_index = match (index, disk) {
        ('.', _) => InIndex::Nothing,
        (_, '.') => InIndex::Same,
        _ => InIndex::Another,
    };
    let file = |path, change, before| ChangedFile {
        path,
        change,
        index: in_index,
        kind,
        before,
    };
    // Only a copy leaves the first file as it is, and then the second one is new.
    let from = from.filter(|_| index == 'R' || disk == 'R');
    Some(match (index, disk) {
        ('R', 'D') => {
            let gone = file(from?, Change::Deleted, before);
            vec![gone, file(path, Change::OnlyInIndex, None)]
        }
        ('R', _) | (_, 'R') => {
            let from = from?;
            vec![file(path, Change::Moved { from }, before)]
        }
        ('A' | 'C', 'D') => vec![file(path, Change::OnlyInIndex, None)],
        ('A' | 'C', _) | (_, 'A' | 'C') => vec![file(path, Change::New, None)],
        ('D', _) | (_, 'D') => vec![file(path, Change::Deleted, before)],
        ('T', _) | (_, 'T') => vec![file(path, Change::AnotherKind, before)],
        ('M', _) | (_, 'M') => vec![file(path, Change::Changed, before)],
        _ => return None,
    })
}

fn conflict(mut rest: &[u8]) -> Option<ChangedFile> {
    let rest = &mut rest;
    let conflict = match field(rest)? {
        "DD" => Conflict::BothDeleted,
        "AU" => Conflict::AddedByUs,
        "UD" => Conflict::DeletedByThem,
        "UA" => Conflict::AddedByThem,
        "DU" => Conflict::DeletedByUs,
        "AA" => Conflict::BothAdded,
        "UU" => Conflict::BothChanged,
        _ => return None,
    };
    let _submodule = field(rest)?;
    let mut kind = None;
    for _ in 0..4 {
        // The last one is that of the file as it is now.
        kind = FileKind::read(field(rest)?).or(kind);
    }
    let _base = CommitId::read(field(rest)?)?;
    let ours = CommitId::read(field(rest)?)?;
    let _theirs = CommitId::read(field(rest)?)?;
    (!rest.is_empty()).then(|| ChangedFile {
        path: RepoPath::from_git(rest),
        change: Change::Conflict(conflict),
        index: InIndex::Nothing,
        kind: kind.unwrap_or(FileKind::File),
        before: (!ours.is_nothing()).then_some(ours),
    })
}

/// Adds the files that Git does not know. A name with a slash at its end is another repository.
fn add_unknown(
    answer: &mut Answer,
    files: &mut BTreeMap<RepoPath, ChangedFile>,
    unknown: Vec<&[u8]>,
) {
    for name in unknown {
        if let Some(folder) = name.strip_suffix(b"/") {
            answer.repositories.push(RepoPath::from_git(folder));
            continue;
        }
        let path = RepoPath::from_git(name);
        if let Some(known) = files.get_mut(&path) {
            // The index has it no more, and the file is there.
            known.change = Change::TakenOut;
            continue;
        }
        let file = ChangedFile {
            path: path.clone(),
            change: Change::New,
            index: InIndex::Nothing,
            kind: FileKind::File,
            before: None,
        };
        files.insert(path, file);
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const ID: &str = "0123456789012345678901234567890123456789";
    const NONE: &str = "0000000000000000000000000000000000000000";

    fn entry(signs: &str, path: &str, from: Option<&str>) -> String {
        let modes = "N... 100644 100644 100644";
        match from {
            Some(from) => format!("2 {signs} {modes} {ID} {ID} R100 {path}\0{from}\0"),
            None => format!("1 {signs} {modes} {ID} {ID} {path}\0"),
        }
    }

    fn path(name: &str) -> RepoPath {
        RepoPath::from_git(name.as_bytes())
    }

    #[test]
    fn every_kind_of_change_is_read() {
        let from = || path("old name");
        for (text, change, index) in [
            (entry(".M", "a b", None), Change::Changed, InIndex::Nothing),
            (entry("M.", "a b", None), Change::Changed, InIndex::Same),
            (entry("MM", "a b", None), Change::Changed, InIndex::Another),
            (entry(".A", "a b", None), Change::New, InIndex::Nothing),
            (entry("AM", "a b", None), Change::New, InIndex::Another),
            (
                entry("AD", "a b", None),
                Change::OnlyInIndex,
                InIndex::Another,
            ),
            (entry(".D", "a b", None), Change::Deleted, InIndex::Nothing),
            (entry("MD", "a b", None), Change::Deleted, InIndex::Another),
            (
                entry(".T", "a b", None),
                Change::AnotherKind,
                InIndex::Nothing,
            ),
            (
                entry("R.", "a b", Some("old name")),
                Change::Moved { from: from() },
                InIndex::Same,
            ),
            (
                entry(".R", "a b", Some("old name")),
                Change::Moved { from: from() },
                InIndex::Nothing,
            ),
            (
                entry("C.", "a b", Some("old name")),
                Change::New,
                InIndex::Same,
            ),
            (
                format!("{}? a b\0", entry("D.", "a b", None)),
                Change::TakenOut,
                InIndex::Same,
            ),
            ("? a b\0".to_owned(), Change::New, InIndex::Nothing),
            (
                format!("u UU N... 100644 100644 100644 100644 {ID} {ID} {ID} a b\0"),
                Change::Conflict(Conflict::BothChanged),
                InIndex::Nothing,
            ),
        ] {
            let answer = read(text.as_bytes()).expect(&text);
            let [file] = answer.files.as_slice() else {
                panic!("{text}: {answer:?}");
            };
            assert_eq!((&file.change, file.index), (&change, index), "{text}");
            assert_eq!(file.path, path("a b"), "{text}");
        }
        let gone = read(entry("RD", "new", Some("old")).as_bytes()).expect("two files");
        let changes: Vec<_> = gone.files.iter().map(|file| &file.change).collect();
        assert_eq!(changes, [&Change::OnlyInIndex, &Change::Deleted]);
    }

    #[test]
    fn the_branch_and_its_upstream_are_read() {
        let text = format!(
            "# branch.oid {ID}\0# branch.head feature/night\0# branch.upstream origin/night\0\
             # branch.ab +2 -1\0# something new\0? nested/\0! target/\0"
        );
        let answer = read(text.as_bytes()).expect("an answer");
        assert_eq!(
            answer.last.map(|last| last.to_string()).as_deref(),
            Some(ID)
        );
        let apart = answer.upstream.and_then(|upstream| upstream.apart);
        let expected = Apart {
            ahead: 2,
            behind: 1,
        };
        assert_eq!(apart, Some(expected));
        assert_eq!(answer.repositories, [path("nested")]);
        assert_eq!(answer.ignored, [path("target")]);
        let new = read(b"# branch.oid (initial)\0# branch.head main\0").expect("an answer");
        assert_eq!(new.last, None);
        assert_eq!(read(b""), Some(Answer::default()));
    }

    #[test]
    fn a_broken_answer_is_no_answer() {
        for text in [
            "? a",
            "x y\0",
            "1 .M N... 100644\0",
            "1 .X N... 100644 100644 100644 a b c\0",
            "2 R. a\0",
            "\0\0",
        ] {
            assert_eq!(read(text.as_bytes()), None, "{text:?}");
        }
        let no_name = format!("1 .M N... 100644 100644 100644 {ID} {NONE} \0");
        assert_eq!(read(no_name.as_bytes()), None);
    }

    proptest! {
        #[test]
        fn any_name_comes_back(names in prop::collection::btree_set("[^\0/][^\0]{0,12}[^\0/]", 0..20)) {
            let text: String = names.iter().map(|name| entry(".M", name, None)).collect();
            let answer = read(text.as_bytes()).expect("an answer");
            let found: std::collections::BTreeSet<_> =
                answer.files.iter().map(|file| file.path.to_git()).collect();
            let names: std::collections::BTreeSet<_> =
                names.into_iter().map(String::into_bytes).collect();
            prop_assert_eq!(found, names);
        }

        #[test]
        fn no_bytes_make_it_fall_over(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
            let _answer = read(&bytes);
        }

        #[test]
        fn nothing_like_an_answer_makes_it_fall_over(text in "([12u?!#] ?[.MADRCU]{0,2} ?[a-f0-9N. ]{0,60}\0){0,5}") {
            let _answer = read(text.as_bytes());
        }
    }
}
