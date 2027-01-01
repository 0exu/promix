use std::collections::{HashMap, VecDeque};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

use crate::git;

pub const MAX_DIFF_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_DIFF_LINES: usize = 400_000;

const MAX_BASELINE_CACHE: usize = 64;
const MAX_BASELINE_CACHE_BYTES: usize = 64 * 1024 * 1024;
const MAX_MYERS_D: usize = 512;
const MAX_MYERS_WORK: usize = 4_000_000;
const MAX_LINE_DIFF_WORK: usize = 8_000_000;
const MAX_WORD_MYERS_D: usize = 64;
const MAX_WORD_MYERS_WORK: usize = 128_000;
const MAX_INLINE_CHARS: usize = 1_000_000;
const MAX_INLINE_LINE_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GitLineKind {
    #[default]
    None,
    Added,
    Modified,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GitDeletion {
    pub count: usize,
    pub top: bool,
}

#[derive(Clone, Debug, Default)]
pub struct GitMarkers {
    kinds: Vec<GitLineKind>,
    inline: HashMap<usize, Box<[Range<usize>]>>,
    deletions: HashMap<usize, GitDeletion>,
}

impl GitMarkers {
    pub fn is_empty(&self) -> bool {
        self.kinds.is_empty() && self.inline.is_empty() && self.deletions.is_empty()
    }

    pub fn kind(&self, line: usize) -> Option<GitLineKind> {
        self.kinds
            .get(line)
            .copied()
            .filter(|kind| *kind != GitLineKind::None)
    }

    pub fn changed_ranges(&self, line: usize) -> Option<&[Range<usize>]> {
        self.inline.get(&line).map(|ranges| &ranges[..])
    }

    pub fn deletion(&self, line: usize) -> Option<GitDeletion> {
        self.deletions.get(&line).copied()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffKey {
    pub editor_id: u64,
    pub revision: u64,
    pub epoch: u64,
    pub repo_root: PathBuf,
    pub path: PathBuf,
}

struct DiffRequest {
    key: DiffKey,
    text: String,
}

pub struct DiffResponse {
    pub key: DiffKey,
    pub markers: Option<GitMarkers>,
}

pub struct DiffWorker {
    tx: Sender<DiffRequest>,
    rx: Receiver<DiffResponse>,
}

impl DiffWorker {
    pub fn spawn() -> Self {
        let (req_tx, req_rx) = mpsc::channel();
        let (resp_tx, resp_rx) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("promix-git-diff".to_string())
            .spawn(move || worker_loop(req_rx, resp_tx));
        Self {
            tx: req_tx,
            rx: resp_rx,
        }
    }

    pub fn submit(&self, key: DiffKey, text: String) {
        let _ = self.tx.send(DiffRequest { key, text });
    }

    pub fn try_recv(&self) -> Option<DiffResponse> {
        self.rx.try_recv().ok()
    }
}

struct CachedBaseline {
    epoch: u64,
    repo_root: PathBuf,
    content: Option<String>,
}

#[derive(Default)]
struct BaselineCache {
    entries: HashMap<PathBuf, CachedBaseline>,
    order: VecDeque<PathBuf>,
    total_bytes: usize,
}

impl BaselineCache {
    fn get(&self, path: &PathBuf) -> Option<&CachedBaseline> {
        self.entries.get(path)
    }

    fn insert(&mut self, path: PathBuf, entry: CachedBaseline) {
        let new_bytes = entry.content.as_ref().map_or(0, String::len);
        if let Some(old) = self.entries.remove(&path) {
            self.total_bytes = self
                .total_bytes
                .saturating_sub(old.content.as_ref().map_or(0, String::len));
        }
        self.order.retain(|existing| existing != &path);
        self.order.push_back(path.clone());
        self.entries.insert(path, entry);
        self.total_bytes = self.total_bytes.saturating_add(new_bytes);
        while self.entries.len() > MAX_BASELINE_CACHE
            || (self.total_bytes > MAX_BASELINE_CACHE_BYTES && self.entries.len() > 1)
        {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(old) = self.entries.remove(&oldest) {
                self.total_bytes = self
                    .total_bytes
                    .saturating_sub(old.content.as_ref().map_or(0, String::len));
            }
        }
    }
}

fn worker_loop(req_rx: Receiver<DiffRequest>, resp_tx: Sender<DiffResponse>) {
    let mut cache = BaselineCache::default();
    while let Ok(first) = req_rx.recv() {
        // Coalesce requests queued behind the one we are about to process,
        // keeping only the latest state for each editor.
        let mut pending: HashMap<u64, DiffRequest> = HashMap::new();
        pending.insert(first.key.editor_id, first);
        while let Ok(request) = req_rx.try_recv() {
            pending.insert(request.key.editor_id, request);
        }
        for (_, request) in pending {
            let key = request.key.clone();
            let markers = compute_markers(&request, &mut cache);
            if resp_tx.send(DiffResponse { key, markers }).is_err() {
                return;
            }
        }
    }
}

fn compute_markers(request: &DiffRequest, cache: &mut BaselineCache) -> Option<GitMarkers> {
    if request.text.len() > MAX_DIFF_BYTES {
        return None;
    }
    let key = &request.key;
    let needs_fetch = match cache.get(&key.path) {
        Some(entry) => entry.epoch != key.epoch || entry.repo_root != key.repo_root,
        None => true,
    };
    if needs_fetch {
        let content = match git::index_baseline(&key.repo_root, &key.path, MAX_DIFF_BYTES) {
            git::IndexBaseline::Text(text) => Some(text),
            git::IndexBaseline::Untracked => Some(String::new()),
            git::IndexBaseline::Ignored | git::IndexBaseline::Skip => None,
        };
        cache.insert(
            key.path.clone(),
            CachedBaseline {
                epoch: key.epoch,
                repo_root: key.repo_root.clone(),
                content,
            },
        );
    }
    let baseline = cache.get(&key.path)?.content.as_deref()?;
    if baseline.len() > MAX_DIFF_BYTES {
        return None;
    }

    let old_lines = normalized_lines(baseline);
    let new_lines = normalized_lines(&request.text);
    if old_lines.len() > MAX_DIFF_LINES || new_lines.len() > MAX_DIFF_LINES {
        return None;
    }
    let blocks = diff_line_blocks(&old_lines, &new_lines);
    let trailing_newline_changed = baseline.ends_with('\n') != request.text.ends_with('\n');
    if blocks.is_empty() && !trailing_newline_changed {
        return Some(GitMarkers::default());
    }
    Some(build_markers(
        &old_lines,
        &new_lines,
        &blocks,
        trailing_newline_changed,
    ))
}

fn normalized_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') {
        lines.pop();
    }
    lines
}

#[derive(Clone, Copy, Debug)]
struct ChangeBlock {
    old_start: usize,
    old_len: usize,
    new_start: usize,
    new_len: usize,
}

fn intern_line<'a>(ids: &mut HashMap<&'a str, u32>, next: &mut u32, line: &'a str) -> u32 {
    if let Some(&id) = ids.get(line) {
        return id;
    }
    let id = *next;
    *next = next.saturating_add(1);
    ids.insert(line, id);
    id
}

fn intern_lines<'a>(old: &[&'a str], new: &[&'a str]) -> (Vec<u32>, Vec<u32>) {
    let mut ids: HashMap<&'a str, u32> =
        HashMap::with_capacity((old.len() + new.len()).min(200_000));
    let mut next = 0u32;
    let mut old_ids = Vec::with_capacity(old.len());
    for &line in old {
        old_ids.push(intern_line(&mut ids, &mut next, line));
    }
    let mut new_ids = Vec::with_capacity(new.len());
    for &line in new {
        new_ids.push(intern_line(&mut ids, &mut next, line));
    }
    (old_ids, new_ids)
}

fn diff_line_blocks(old: &[&str], new: &[&str]) -> Vec<ChangeBlock> {
    let mut prefix = 0usize;
    while prefix < old.len() && prefix < new.len() && old[prefix] == new[prefix] {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < old.len() - prefix
        && suffix < new.len() - prefix
        && old[old.len() - 1 - suffix] == new[new.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let old_end = old.len() - suffix;
    let new_end = new.len() - suffix;
    if prefix == old_end && prefix == new_end {
        return Vec::new();
    }
    if prefix == old_end || prefix == new_end {
        return vec![ChangeBlock {
            old_start: prefix,
            old_len: old_end - prefix,
            new_start: prefix,
            new_len: new_end - prefix,
        }];
    }

    // Only intern and diff the changed middle window; for typical single-line
    // edits this keeps work proportional to the edit instead of the file.
    let old_slice = &old[prefix..old_end];
    let new_slice = &new[prefix..new_end];
    let (old_ids, new_ids) = intern_lines(old_slice, new_slice);
    let mut blocks = Vec::new();
    let mut budget = MAX_LINE_DIFF_WORK;
    let mut stack = vec![(0usize, old_ids.len(), 0usize, new_ids.len())];
    while let Some((mut o0, mut o1, mut n0, mut n1)) = stack.pop() {
        while o0 < o1 && n0 < n1 && old_ids[o0] == new_ids[n0] {
            o0 += 1;
            n0 += 1;
        }
        while o0 < o1 && n0 < n1 && old_ids[o1 - 1] == new_ids[n1 - 1] {
            o1 -= 1;
            n1 -= 1;
        }
        if o0 == o1 && n0 == n1 {
            continue;
        }
        if o0 == o1 || n0 == n1 || budget == 0 {
            blocks.push(ChangeBlock {
                old_start: o0,
                old_len: o1 - o0,
                new_start: n0,
                new_len: n1 - n0,
            });
            continue;
        }
        let local_anchors = patience_anchors(&old_ids[o0..o1], &new_ids[n0..n1], &mut budget);
        if !local_anchors.is_empty() {
            let mut gaps = Vec::with_capacity(local_anchors.len() + 1);
            let mut cur_o = o0;
            let mut cur_n = n0;
            for (anchor_o, anchor_n) in local_anchors {
                let ao = o0 + anchor_o;
                let an = n0 + anchor_n;
                if cur_o < ao || cur_n < an {
                    gaps.push((cur_o, ao, cur_n, an));
                }
                cur_o = ao + 1;
                cur_n = an + 1;
            }
            if cur_o < o1 || cur_n < n1 {
                gaps.push((cur_o, o1, cur_n, n1));
            }
            for gap in gaps.into_iter().rev() {
                stack.push(gap);
            }
            continue;
        }
        if let Some(matches) = myers_matches(
            &old_ids[o0..o1],
            &new_ids[n0..n1],
            MAX_MYERS_D,
            MAX_MYERS_WORK,
            &mut budget,
        ) {
            emit_blocks_from_matches(o0, o1, n0, n1, &matches, &mut blocks);
        } else {
            blocks.push(ChangeBlock {
                old_start: o0,
                old_len: o1 - o0,
                new_start: n0,
                new_len: n1 - n0,
            });
        }
    }
    if prefix > 0 {
        for block in &mut blocks {
            block.old_start += prefix;
            block.new_start += prefix;
        }
    }
    blocks
}

fn emit_blocks_from_matches(
    o0: usize,
    o1: usize,
    n0: usize,
    n1: usize,
    matches: &[(usize, usize)],
    blocks: &mut Vec<ChangeBlock>,
) {
    let mut prev_o = 0usize;
    let mut prev_n = 0usize;
    let old_len = o1 - o0;
    let new_len = n1 - n0;
    for &(mo, mn) in matches {
        if mo > prev_o || mn > prev_n {
            blocks.push(ChangeBlock {
                old_start: o0 + prev_o,
                old_len: mo - prev_o,
                new_start: n0 + prev_n,
                new_len: mn - prev_n,
            });
        }
        prev_o = mo + 1;
        prev_n = mn + 1;
    }
    if prev_o < old_len || prev_n < new_len {
        blocks.push(ChangeBlock {
            old_start: o0 + prev_o,
            old_len: old_len - prev_o,
            new_start: n0 + prev_n,
            new_len: new_len - prev_n,
        });
    }
}

fn spend(budget: &mut usize) -> bool {
    if *budget == 0 {
        false
    } else {
        *budget -= 1;
        true
    }
}

fn patience_anchors(old: &[u32], new: &[u32], budget: &mut usize) -> Vec<(usize, usize)> {
    let mut old_counts: HashMap<u32, (usize, usize)> = HashMap::with_capacity(old.len());
    for (index, &token) in old.iter().enumerate() {
        if !spend(budget) {
            return Vec::new();
        }
        let entry = old_counts.entry(token).or_insert((0, index));
        entry.0 += 1;
    }
    let mut new_counts: HashMap<u32, (usize, usize)> = HashMap::with_capacity(new.len());
    for (index, &token) in new.iter().enumerate() {
        if !spend(budget) {
            return Vec::new();
        }
        let entry = new_counts.entry(token).or_insert((0, index));
        entry.0 += 1;
    }
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (index, &token) in old.iter().enumerate() {
        if !spend(budget) {
            return Vec::new();
        }
        if let Some(&(old_count, _)) = old_counts.get(&token)
            && old_count == 1
            && let Some(&(new_count, new_index)) = new_counts.get(&token)
            && new_count == 1
        {
            pairs.push((index, new_index));
        }
    }
    if pairs.is_empty() {
        return Vec::new();
    }
    let mut tails: Vec<(usize, usize)> = Vec::new();
    let mut previous = vec![usize::MAX; pairs.len()];
    for (pair_index, &(_, new_index)) in pairs.iter().enumerate() {
        if !spend(budget) {
            return Vec::new();
        }
        let position = tails.partition_point(|&(value, _)| value < new_index);
        if position > 0 {
            previous[pair_index] = tails[position - 1].1;
        }
        if position == tails.len() {
            tails.push((new_index, pair_index));
        } else {
            tails[position] = (new_index, pair_index);
        }
    }
    let mut anchors = Vec::new();
    if let Some(&(_, mut index)) = tails.last() {
        loop {
            anchors.push(pairs[index]);
            let prev = previous[index];
            if prev == usize::MAX {
                break;
            }
            index = prev;
        }
    }
    anchors.reverse();
    anchors
}

fn myers_matches<T: PartialEq>(
    a: &[T],
    b: &[T],
    max_d: usize,
    max_work: usize,
    budget: &mut usize,
) -> Option<Vec<(usize, usize)>> {
    let n = a.len();
    let m = b.len();
    if n == 0 || m == 0 {
        return Some(Vec::new());
    }
    let max = n + m;
    let max_d = max_d.min(max);
    let offset = max_d as isize + 1;
    let width = 2 * max_d + 3;
    let mut v = vec![0isize; width];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut work = 0usize;
    for d in 0..=max_d {
        let di = d as isize;
        for k in (-di..=di).step_by(2) {
            work = work.saturating_add(1);
            if work > max_work || !spend(budget) {
                return None;
            }
            let index = (k + offset) as usize;
            let mut x = if k == -di || (k != di && v[index - 1] < v[index + 1]) {
                v[index + 1]
            } else {
                v[index - 1] + 1
            };
            let mut y = x - k;
            while x < n as isize && y < m as isize && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
                work = work.saturating_add(1);
                if work > max_work || !spend(budget) {
                    return None;
                }
            }
            v[index] = x;
            if x >= n as isize && y >= m as isize {
                trace.push(v.clone());
                return Some(myers_backtrack(&trace, di, n as isize, m as isize, offset));
            }
        }
        trace.push(v.clone());
    }
    None
}

fn myers_backtrack(
    trace: &[Vec<isize>],
    found_d: isize,
    n: isize,
    m: isize,
    offset: isize,
) -> Vec<(usize, usize)> {
    let mut x = n;
    let mut y = m;
    let mut matches = Vec::new();
    for d in (1..=found_d).rev() {
        let previous = &trace[(d - 1) as usize];
        let k = x - y;
        let index = (k + offset) as usize;
        let prev_k = if k == -d || (k != d && previous[index - 1] < previous[index + 1]) {
            k + 1
        } else {
            k - 1
        };
        let prev_x = previous[(prev_k + offset) as usize];
        let prev_y = prev_x - prev_k;
        let start_x = if prev_k == k - 1 { prev_x + 1 } else { prev_x };
        let start_y = start_x - k;
        while x > start_x && y > start_y {
            x -= 1;
            y -= 1;
            matches.push((x as usize, y as usize));
        }
        x = prev_x;
        y = prev_y;
    }
    while x > 0 && y > 0 {
        x -= 1;
        y -= 1;
        matches.push((x as usize, y as usize));
    }
    matches.reverse();
    matches
}

fn add_deletion(map: &mut HashMap<usize, GitDeletion>, anchor: usize, count: usize, top: bool) {
    if count == 0 {
        return;
    }
    match map.get_mut(&anchor) {
        Some(existing) => {
            existing.count = existing.count.saturating_add(count);
            existing.top |= top;
        }
        None => {
            map.insert(anchor, GitDeletion { count, top });
        }
    }
}

fn build_markers(
    old_lines: &[&str],
    new_lines: &[&str],
    blocks: &[ChangeBlock],
    trailing_newline_changed: bool,
) -> GitMarkers {
    let mut kinds = if blocks.iter().any(|block| block.new_len > 0)
        || (trailing_newline_changed && !new_lines.is_empty())
    {
        vec![GitLineKind::None; new_lines.len()]
    } else {
        Vec::new()
    };
    let mut inline: HashMap<usize, Box<[Range<usize>]>> = HashMap::new();
    let mut deletions: HashMap<usize, GitDeletion> = HashMap::new();
    let mut inline_budget = MAX_INLINE_CHARS;

    for block in blocks {
        let paired = block.old_len.min(block.new_len);
        for pair_index in 0..paired {
            let old_index = block.old_start + pair_index;
            let new_index = block.new_start + pair_index;
            if new_index < kinds.len() {
                kinds[new_index] = GitLineKind::Modified;
            }
            let old_line = old_lines.get(old_index).copied().unwrap_or("");
            let new_line = new_lines.get(new_index).copied().unwrap_or("");
            if old_line == new_line || new_line.is_empty() {
                continue;
            }
            let cost = old_line.len().saturating_add(new_line.len());
            if cost <= MAX_INLINE_LINE_BYTES && cost <= inline_budget {
                inline_budget -= cost;
                let ranges = word_changed_ranges(old_line, new_line);
                if !ranges.is_empty() {
                    inline.insert(new_index, ranges.into_boxed_slice());
                }
            }
        }
        for added_index in paired..block.new_len {
            let new_index = block.new_start + added_index;
            if new_index < kinds.len() {
                kinds[new_index] = GitLineKind::Added;
            }
        }
        let extra_deleted = block.old_len.saturating_sub(paired);
        if extra_deleted > 0 {
            if block.new_len > 0 {
                let anchor = block.new_start + block.new_len - 1;
                add_deletion(&mut deletions, anchor, extra_deleted, false);
            } else if block.new_start == 0 {
                add_deletion(&mut deletions, 0, extra_deleted, true);
            } else {
                add_deletion(&mut deletions, block.new_start - 1, extra_deleted, false);
            }
        }
    }

    if trailing_newline_changed
        && !new_lines.is_empty()
        && let Some(last) = kinds.last_mut()
        && *last == GitLineKind::None
    {
        *last = GitLineKind::Modified;
    }
    while kinds.last() == Some(&GitLineKind::None) {
        kinds.pop();
    }
    GitMarkers {
        kinds,
        inline,
        deletions,
    }
}

fn token_class(c: char) -> u8 {
    if c.is_alphanumeric() || c == '_' {
        1
    } else if c.is_whitespace() {
        2
    } else {
        3
    }
}

fn word_tokens(line: &str) -> Vec<(usize, usize, &str)> {
    let mut tokens = Vec::new();
    let mut iter = line.char_indices().peekable();
    let mut char_index = 0usize;
    while let Some((start_byte, c)) = iter.next() {
        let class = token_class(c);
        let start_char = char_index;
        char_index += 1;
        let mut end_byte = start_byte + c.len_utf8();
        let mut end_char = char_index;
        while let Some(&(next_byte, next_c)) = iter.peek() {
            if token_class(next_c) != class {
                break;
            }
            iter.next();
            end_byte = next_byte + next_c.len_utf8();
            char_index += 1;
            end_char = char_index;
        }
        tokens.push((start_char, end_char, &line[start_byte..end_byte]));
    }
    tokens
}

fn fallback_changed_ranges(old: &str, new: &str) -> Vec<Range<usize>> {
    let old_chars: Vec<char> = old.chars().collect();
    let new_chars: Vec<char> = new.chars().collect();
    let mut prefix = 0usize;
    while prefix < old_chars.len()
        && prefix < new_chars.len()
        && old_chars[prefix] == new_chars[prefix]
    {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < old_chars.len() - prefix
        && suffix < new_chars.len() - prefix
        && old_chars[old_chars.len() - 1 - suffix] == new_chars[new_chars.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let start = prefix;
    let end = new_chars.len() - suffix;
    if start < end {
        std::iter::once(start..end).collect()
    } else {
        Vec::new()
    }
}

fn word_changed_ranges(old: &str, new: &str) -> Vec<Range<usize>> {
    if old == new || new.is_empty() {
        return Vec::new();
    }
    let old_tokens = word_tokens(old);
    let new_tokens = word_tokens(new);
    if old_tokens.is_empty() || new_tokens.is_empty() {
        let len = new.chars().count();
        return if len > 0 {
            std::iter::once(0..len).collect()
        } else {
            Vec::new()
        };
    }
    let old_words: Vec<&str> = old_tokens.iter().map(|token| token.2).collect();
    let new_words: Vec<&str> = new_tokens.iter().map(|token| token.2).collect();
    let mut word_budget = MAX_WORD_MYERS_WORK;
    let Some(matches) = myers_matches(
        &old_words,
        &new_words,
        MAX_WORD_MYERS_D,
        MAX_WORD_MYERS_WORK,
        &mut word_budget,
    ) else {
        return fallback_changed_ranges(old, new);
    };
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut match_index = 0usize;
    for (new_index, token) in new_tokens.iter().enumerate() {
        while match_index < matches.len() && matches[match_index].1 < new_index {
            match_index += 1;
        }
        let matched = matches
            .get(match_index)
            .is_some_and(|&(_, matched_new)| matched_new == new_index);
        if matched {
            continue;
        }
        let start = token.0;
        let end = token.1;
        if start == end {
            continue;
        }
        if let Some(last) = ranges.last_mut()
            && last.end == start
        {
            last.end = end;
        } else {
            ranges.push(start..end);
        }
    }
    ranges
}
