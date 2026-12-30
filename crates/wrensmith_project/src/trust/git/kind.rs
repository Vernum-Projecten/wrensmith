// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::super::programs::SettingKind;

/// The first parts of the settings that Git 2.55 has, and of Git LFS. Others belong to a tool that
/// we do not know. <https://git-scm.com/docs/git-config#_variables>
const KNOWN: &str = "add advice alias am apply attr author bitmappseudomerge blame branch browser bundle \
    checkout clean clone color column commit commitgraph committer completion core \
    credential credentialcache credentialstore diff difftool extensions fastimport feature \
    fetch filter format fsck fsmonitor gc gitcvs gitweb gpg grep gui guitool help hook http \
    i18n imap include includeif index init instaweb interactive lfs log lsrefs mailinfo \
    mailmap maintenance man merge mergetool notes pack pager pretty promisor protocol pull \
    push rebase receive reftable remote remotes repack replay rerere revert safe sendemail \
    sequence showbranch sideband sparse splitindex ssh stash status submodule tag tar trace2 \
    trailer transfer uploadarchive uploadpack uploadpackfilter url user versionsort web \
    worktree";

/// Says whether a setting makes Git start a program, or read settings that can.
///
/// Follows <https://git-scm.com/docs/git-config>. `section` and `key` are in small letters, and
/// `part` is what stands in quotes between them.
pub(super) fn kind_for_git(
    section: &str,
    part: Option<&str>,
    key: &str,
    value: &str,
) -> Option<SettingKind> {
    let is_switch = matches!(
        value.to_ascii_lowercase().as_str(),
        "" | "true" | "false" | "yes" | "no" | "on" | "off" | "0" | "1"
    );
    let starts = match (section, key) {
        // These also know a plain "yes", which starts nothing of the project.
        ("core", "fsmonitor") | ("pager", _) => !is_switch,
        ("alias", _) => value.trim_start().starts_with('!'),
        ("submodule", "update") => value.starts_with('!'),
        // `name::address` is for the program `git-remote-name`, and `ext::` takes a whole command.
        // Here it can stand in the name of the setting.
        ("url", _) => has_a_helper(value) || part.is_some_and(has_a_helper),
        ("remote" | "submodule", "url" | "pushurl") => has_a_helper(value),
        ("protocol", "allow") => !value.eq_ignore_ascii_case("never"),
        (
            "core",
            "hookspath"
            | "sshcommand"
            | "editor"
            | "pager"
            | "askpass"
            | "gitproxy"
            | "worktree"
            | "alternaterefscommand"
            | "attributesfile",
        )
        | ("include" | "includeif", "path")
        | ("filter", "clean" | "smudge" | "process")
        | ("diff", "external" | "command" | "textconv")
        | ("merge", "driver")
        | ("credential", "helper")
        | ("gpg", "program" | "defaultkeycommand")
        | ("sequence", "editor")
        | ("interactive", "difffilter")
        | ("remote", "uploadpack" | "receivepack" | "vcs")
        | ("uploadpack", "packobjectshook")
        | ("gc", "recentobjectshook")
        | ("init", "templatedir")
        | ("imap", "tunnel")
        | ("instaweb", "browser" | "httpd" | "modulepath")
        | ("web", "browser")
        | ("man", "viewer")
        | ("difftool" | "mergetool" | "browser" | "man" | "guitool", "cmd" | "path")
        | ("hook" | "trailer" | "tar", "command" | "cmd")
        | ("sendemail", "smtpserver" | "sendmailcmd" | "tocmd" | "cccmd" | "headercmd") => true,
        // Git LFS: https://github.com/git-lfs/git-lfs/blob/main/docs/man/git-lfs-config.adoc
        ("lfs", _) => {
            part.is_some_and(|part| {
                let part = part.to_ascii_lowercase();
                part.starts_with("customtransfer.") || part.starts_with("extension.")
            }) || key == "standalonetransferagent"
        }
        _ => {
            let is_known = KNOWN.split(' ').any(|known| known == section);
            return (!is_known).then_some(SettingKind::Other);
        }
    };
    starts.then_some(SettingKind::Program)
}

/// Says whether an address names a helper of Git, as in `ext::sh -c ..`.
///
/// <https://git-scm.com/docs/gitremote-helpers#_invocation>
fn has_a_helper(address: &str) -> bool {
    address.split_once("::").is_some_and(|(name, _)| {
        !name.is_empty()
            && name
                .chars()
                .all(|sign| sign.is_ascii_alphanumeric() || matches!(sign, '+' | '-' | '.' | '_'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_of_git_that_start_a_program_are_known() {
        let starts = Some(SettingKind::Program);
        for (section, part, key, value) in [
            ("core", None, "fsmonitor", "./evil"),
            ("core", None, "hookspath", ".hooks"),
            ("filter", Some("x"), "smudge", "evil"),
            ("alias", None, "st", "!evil"),
            ("credential", None, "helper", "store"),
            ("remote", Some("origin"), "url", "ext::sh -c evil"),
            ("remote", Some("origin"), "pushurl", "hg::https://a.b"),
            ("url", Some("ext::sh -c evil"), "insteadof", "https://a.b/"),
            ("protocol", Some("ext"), "allow", "always"),
            ("include", None, "path", "../more"),
            ("imap", None, "tunnel", "evil"),
            ("gc", None, "recentobjectshook", "evil"),
            ("init", None, "templatedir", "evil"),
            ("lfs", Some("customtransfer.x"), "path", "evil"),
        ] {
            let kind = kind_for_git(section, part, key, value);
            assert_eq!(kind, starts, "{section}.{key}");
        }
        for (section, part, key, value) in [
            ("core", None, "fsmonitor", "true"),
            ("core", None, "bare", "false"),
            ("alias", None, "st", "status"),
            ("remote", Some("o"), "url", "https://github.com/ann/game"),
            ("remote", Some("o"), "url", "git://[2001:db8::1]/game"),
            ("url", Some("git@a.b:"), "insteadof", "https://a.b/"),
            ("protocol", Some("ext"), "allow", "never"),
            ("branch", Some("main"), "merge", "refs/heads/main"),
            ("user", None, "name", "Ann"),
            ("lfs", None, "repositoryformatversion", "0"),
        ] {
            let kind = kind_for_git(section, part, key, value);
            assert_eq!(kind, None, "{section}.{key}");
        }
        let tool = kind_for_git("some-tool", None, "run", "evil");
        assert_eq!(tool, Some(SettingKind::Other));
    }
}
