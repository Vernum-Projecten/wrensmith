// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufWriter, Write as _};
use std::path::Path;

use super::adding::{nameless, write_list, write_pack};
use super::{Contents, Hash, Line, Spot, entries};
use crate::work::Step;
use crate::{StoreError, Work};

impl Contents {
    /// Removes every content that is not needed.
    ///
    /// Stopping it halfway does no harm: what is left goes the next time.
    pub(crate) fn sweep(
        &mut self,
        needed: &BTreeSet<Hash>,
        work: &Work<'_>,
    ) -> Result<(), StoreError> {
        let names: BTreeSet<String> = needed.iter().map(ToString::to_string).collect();
        let mut done = 0_u64;
        for folder in entries(&self.folder.join("files"))? {
            // The Finder leaves files such as `.DS_Store` wherever somebody looks.
            if !folder.is_dir() {
                continue;
            }
            for path in entries(&folder)? {
                work.check()?;
                work.tell(Step::Cleaning, done, None);
                done = done.saturating_add(1);
                let name = path.file_name().and_then(|name| name.to_str());
                if !name.is_some_and(|name| names.contains(name)) {
                    remove(&path)?;
                }
            }
        }
        let mut lists: BTreeMap<u64, Vec<Line>> = BTreeMap::new();
        for (hash, spot) in &self.small {
            lists.entry(spot.pack).or_default().push(Line {
                hash: *hash,
                offset: spot.offset,
                size: spot.size,
            });
        }
        let packs = self.numbered("packs")?;
        let packs: BTreeSet<u64> = packs.into_iter().map(|(_, number)| number).collect();
        for number in packs {
            work.check()?;
            if self.without_list.contains(&number) {
                continue;
            }
            // A pack without a list is from a checkpoint that was never finished, or everything in it
            // stands in another one too.
            let lines = lists.remove(&number).unwrap_or_default();
            self.shrink(number, &lines, needed)?;
        }
        Ok(())
    }

    /// Writes a pack again when less than half of it is needed, and removes one that nobody needs.
    fn shrink(
        &mut self,
        number: u64,
        lines: &[Line],
        needed: &BTreeSet<Hash>,
    ) -> Result<(), StoreError> {
        let total: u64 = lines.iter().map(|line| line.size).sum();
        let used: Vec<&Line> = lines
            .iter()
            .filter(|line| needed.contains(&line.hash))
            .collect();
        let bytes: u64 = used.iter().map(|line| line.size).sum();
        if !used.is_empty() && bytes.saturating_mul(2) >= total {
            return Ok(());
        }
        if !used.is_empty() {
            let mut pack = BufWriter::new(nameless(&self.folder)?);
            let mut moved = Vec::new();
            let mut offset = 0;
            for line in used {
                let bytes = match self.bytes(line.hash) {
                    // The pack stays as it is, because a part of it is damaged.
                    Err(StoreError::Damaged(_)) => return Ok(()),
                    bytes => bytes?,
                };
                pack.write_all(&bytes)
                    .map_err(|source| StoreError::at(&self.folder, source))?;
                moved.push(Line {
                    offset,
                    ..line.clone()
                });
                offset = offset.saturating_add(line.size);
            }
            let next = self.next_pack;
            write_pack(pack, &self.pack(next, "pack"))?;
            write_list(
                &self.pack(next, "json"),
                &moved.iter().collect::<Vec<&Line>>(),
            )?;
            self.next_pack = next.saturating_add(1);
            for line in moved {
                let spot = Spot {
                    pack: next,
                    offset: line.offset,
                    size: line.size,
                };
                self.small.insert(line.hash, spot);
            }
        }
        self.small.retain(|_, spot| spot.pack != number);
        self.remove_pack(number)
    }

    /// The list goes first, so none is there without its pack.
    fn remove_pack(&self, number: u64) -> Result<(), StoreError> {
        remove(&self.pack(number, "json"))?;
        remove(&self.pack(number, "pack"))
    }
}

fn remove(path: &Path) -> Result<(), StoreError> {
    match fs::remove_file(path) {
        Err(source) if source.kind() != io::ErrorKind::NotFound => {
            Err(StoreError::at(path, source))
        }
        _ => Ok(()),
    }
}
