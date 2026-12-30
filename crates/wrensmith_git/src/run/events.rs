// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead as _, BufReader, Read as _};
use std::path::Path;

use serde::Deserialize;

/// A hook can start thousands of commands of Git, and each writes here.
const MOST: u64 = 8 * 1024 * 1024;

/// One line of the events that Git writes.
///
/// <https://git-scm.com/docs/api-trace2#_event_format>
#[derive(Deserialize)]
struct Event {
    #[serde(rename = "event")]
    what: String,
    #[serde(default)]
    sid: String,
    child_id: Option<i64>,
    child_class: Option<String>,
    hook_name: Option<String>,
    code: Option<i64>,
}

/// Returns the name of the last hook of this command that ended with a failure.
///
/// Git itself says nothing when a hook stops a commit, so its words alone do not tell.
pub(super) fn failed_hook(file: &Path) -> Option<String> {
    // NOTE: our own design; without the file the failure is still told, only not whose it was.
    let file = File::open(file).ok()?;
    let mut hooks = BTreeMap::new();
    let mut failed = None;
    for line in BufReader::new(file.take(MOST)).split(b'\n') {
        let Ok(event) = serde_json::from_slice::<Event>(&line.ok()?) else {
            continue;
        };
        let child = (event.sid, event.child_id);
        match event.what.as_str() {
            "child_start" if event.child_class.as_deref() == Some("hook") => {
                hooks.insert(child, event.hook_name.unwrap_or_default());
            }
            "child_exit" if event.code != Some(0) => {
                failed = hooks.remove(&child).or(failed);
            }
            _ => {}
        }
    }
    failed
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    #[test]
    fn the_hook_that_failed_is_found() -> std::io::Result<()> {
        let mut file = tempfile::NamedTempFile::new()?;
        assert_eq!(failed_hook(file.path()), None);
        file.write_all(
            br#"{"event":"child_start","sid":"a","child_id":0,"child_class":"hook","hook_name":"pre-commit"}
{"event":"child_start","sid":"a/b","child_id":0,"child_class":"?"}
{"event":"child_exit","sid":"a/b","child_id":0,"code":1}
{"event":"child_exit","sid":"a","child_id":0,"code":0}
rubbish
{"event":"child_start","sid":"a","child_id":1,"child_class":"hook","hook_name":"commit-msg"}
{"event":"child_exit","sid":"a","child_id":1,"code":3}
{"event":"exit","sid":"a","code":1}
"#,
        )?;
        assert_eq!(failed_hook(file.path()).as_deref(), Some("commit-msg"));
        assert_eq!(failed_hook(Path::new("/nowhere/at all")), None);
        Ok(())
    }
}
