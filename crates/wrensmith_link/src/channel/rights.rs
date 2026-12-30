// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Who may open a named pipe on Windows.

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind, get_current_pid};

/// Returns the access rule of a pipe that only this user can open, also when one of the two
/// processes runs as administrator and the other does not.
///
/// The rule names the user. Microsoft documents that the owner of what an administrator makes
/// can be the group of administrators, which a process without those rights does not count in.
/// The last part gives the pipe the usual level of trust, because a process of a lower level
/// cannot write to one of a higher level.
#[must_use]
pub fn only_this_user() -> String {
    // NOTE: Microsoft, "Security Descriptor String Format"; `OW` is the owner of the pipe,
    // which is right for everyone who does not start the app as administrator.
    let user = user().unwrap_or_else(|| "OW".to_owned());
    format!("D:P(A;;GA;;;{user})S:(ML;;NW;;;ME)")
}

/// Asks the system for the id of the user, such as `S-1-5-21-1-2-3-1001`.
fn user() -> Option<String> {
    let process = get_current_pid().ok()?;
    let mut system = System::new().ok()?;
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[process]),
        false,
        ProcessRefreshKind::nothing().with_user(UpdateKind::Always),
    );
    let user = system.process(process)?.user_id()?.to_string();
    is_user_id(&user).then_some(user)
}

/// Whether the text is an id and nothing that would change the meaning of the rule.
fn is_user_id(user: &str) -> bool {
    user.strip_prefix("S-1-").is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'-')
    })
}

#[cfg(test)]
mod tests {
    use super::{is_user_id, only_this_user, user};

    #[test]
    fn the_rule_names_this_user() {
        let user = user().expect("Windows knows who runs this");
        assert_eq!(
            only_this_user(),
            format!("D:P(A;;GA;;;{user})S:(ML;;NW;;;ME)")
        );
    }

    #[test]
    fn only_an_id_gets_into_the_rule() {
        assert!(is_user_id("S-1-5-21-1-2-3-1001"));
        for text in ["", "S-1-", "WD", "S-1-1-0)(A;;GA;;;WD"] {
            assert!(!is_user_id(text), "{text}");
        }
    }
}
