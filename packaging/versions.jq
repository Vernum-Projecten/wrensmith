# SPDX-FileCopyrightText: 2026 Wrensmith contributors
# SPDX-License-Identifier: MIT OR Apache-2.0
# Makes the file about the newest version of one line from the releases of GitHub. versions.sh gives it
# $line, $expires, $oldest and $signatures, which has the signature of each package by its name.
# https://docs.github.com/en/rest/releases/releases

def numbers: ltrimstr("v") | split(".") | map(tonumber);

# Finds the one package for a system.
def package($all; $end; $os; $arch; $format):
  [$all[] | select(.name | endswith($end))] as $found
  | if ($found | length) != 1 then error("the release needs one file that ends with \($end)") else $found[0] end
  | if (.digest // "") | startswith("sha256:") then . else error("\(.name) has no hash") end
  | {
      name, url: .browser_download_url, os: $os, arch: $arch, format: $format, size,
      sha256: (.digest | ltrimstr("sha256:")),
      signature: ($signatures[.name] // error("\(.name) has no signature")),
      minimum_os_version: $oldest[$os]
    };

[.[] | select((.draft or .prerelease) | not) | select(.tag_name | test("^v[0-9]+\\.[0-9]+\\.[0-9]+$"))
  | select("\(.tag_name | numbers[0]).x" == $line)]
| sort_by(.tag_name | numbers) | reverse
| .[0] as $newest
| {
    schema_version: 1, app_id: "eu.wrensmith.Wrensmith", channel: $line,
    version: ($newest.tag_name | ltrimstr("v")),
    published_at: $newest.published_at, expires: $expires, release_url: $newest.html_url,
    # The app reads a heading for each version, and shows those that are newer than its own.
    notes: (map("# \(.tag_name | ltrimstr("v")), \(.published_at | fromdate | strftime("%-d %B %Y"))\n\n"
      + ((.body // "") | gsub("\r"; "") | gsub("^\\s+|\\s+$"; "")) + "\n") | join("\n")),
    assets: [
      package($newest.assets; "-macos-arm64.tar.gz"; "macos"; "aarch64"; "tar.gz"),
      package($newest.assets; "-windows-x86_64.msi"; "windows"; "x86_64"; "msi"),
      package($newest.assets; "-linux-x86_64.AppImage"; "linux"; "x86_64"; "appimage"),
      package($newest.assets; "_amd64.deb"; "linux"; "x86_64"; "deb")
    ]
  }
