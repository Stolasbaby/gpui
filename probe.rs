use std::{borrow::Cow, hint::black_box, time::Instant};
use unicode_segmentation::UnicodeSegmentation as _;

#[cfg(not(mutant))]
include!("out/actual.rs");
#[cfg(mutant)]
include!("out/mutant.rs");
#[cfg(compare)]
include!("out/variant.rs");
include!("out/unicode.rs");

fn run(id: usize, len: usize) -> FontRun {
    FontRun { font_id: FontId(id), len }
}

// Independently assign ownership to bytes. Each contiguous stretch of the same
// requested FontId *within a cluster* belongs to its first byte's style. Bytes
// after the covered prefix have no style. No shifting of original boundaries.
fn reference(text: &str, runs: &[FontRun]) -> Vec<FontRun> {
    let owners: Vec<_> = runs.iter().enumerate()
        .flat_map(|(i, r)| std::iter::repeat_n(i, r.len)).collect();
    let mut out = runs.to_vec();
    for r in &mut out { r.len = 0; }
    let mut pos = 0;
    for cluster in text.graphemes(true) {
        let end = (pos + cluster.len()).min(owners.len());
        for stretch in owners[pos..end].chunk_by(|&a, &b| runs[a].font_id == runs[b].font_id) {
            out[stretch[0]].len += stretch.len();
        }
        pos = end;
        if pos == owners.len() { break; }
    }
    assert_eq!(pos, owners.len());
    out
}

// At every UTF-16 position used by typography, fallback and the renderer,
// the requested FontId (including its fallback configuration) must be stable.
fn wide<'a>(text: &'a str, runs: &'a [FontRun]) -> impl Iterator<Item = (u16, FontId)> + 'a {
    let mut rest = text;
    runs.iter().flat_map(move |r| {
        let (span, tail) = rest.split_at(r.len);
        rest = tail;
        span.encode_utf16().map(move |unit| (unit, r.font_id))
    })
}

#[derive(Default, Debug)]
struct Counts {
    cases: usize, borrowed: usize, changed: usize, starts_empty: usize,
    partial: usize, mixed: usize, mixed_changed: usize, max_runs: usize,
}

fn check(text: &str, input: &[FontRun], c: &mut Counts) {
    let expect = reference(text, input);
    let actual = grapheme_aligned_runs(text, input);
    assert_eq!(actual.as_ref(), expect, "wrong runs: {text:?} {input:?}");
    assert_eq!(matches!(actual, Cow::Borrowed(_)), input == expect);
    if let Cow::Borrowed(s) = &actual { assert!(std::ptr::eq(*s, input)); }
    assert!(wide(text, input).eq(wide(text, &actual)));
    assert!(matches!(grapheme_aligned_runs(text, &actual), Cow::Borrowed(_)));
    #[cfg(compare)] {
        let variant = candidate(text, input);
        assert_eq!(variant.as_ref(), expect, "candidate: {text:?} {input:?}");
        assert_eq!(matches!(variant, Cow::Borrowed(_)), input == expect);
        assert!(matches!(candidate(text, &variant), Cow::Borrowed(_)));
    }
    c.cases += 1;
    c.borrowed += usize::from(input == expect);
    c.changed += usize::from(input != expect);
    c.starts_empty += usize::from(input.first().is_some_and(|r| r.len == 0));
    c.partial += usize::from(input.iter().map(|r| r.len).sum::<usize>() < text.len());
    let mut ids = input.iter().filter(|r| r.len > 0).map(|r| r.font_id);
    let first = ids.next();
    if ids.any(|id| Some(id) != first) {
        c.mixed += 1;
        c.mixed_changed += usize::from(input != expect);
    }
    c.max_runs = c.max_runs.max(input.len());
}

// All prefix lengths, all partitions on scalar boundaries and three distinct
// IDs, plus leading, interleaved, trailing and consecutive empty runs.
fn partitions(text: &str, suffix: &str, runs: &mut Vec<FontRun>, c: &mut Counts) {
    check(text, runs, c);
    for zero in 0..3 {
        let mut v = vec![run(zero, 0)];
        v.extend_from_slice(runs);
        check(text, &v, c);
    }
    let mut v = vec![run(2, 0), run(1, 0)];
    for r in runs.iter() { v.extend([*r, run((r.font_id.0+1)%3, 0)]); }
    check(text, &v, c);
    for (i, ch) in suffix.char_indices() {
        let end = i + ch.len_utf8();
        for id in 0..3 {
            runs.push(run(id, end));
            partitions(text, &suffix[end..], runs, c);
            runs.pop();
        }
    }
}

fn verify() {
    let mut c = Counts::default();
    let samples = ["", "x", ">>>", "é", "e\u{301}>>", "v\u{304}v", "e\u{301}\u{323}>>",
        "x\u{301}\u{323}\u{300}y", "\u{301}\u{300}x", "\u{feff}a\u{308}", "א\u{5b0}ב",
        "ب\u{64e}", "か\u{3099}", "각x", "क्‍षि", "क्षि", "नि", "👨‍👩‍👧‍👦", "👩🏿‍💻!",
        "🇯🇵🇨🇦🇩", "1\u{fe0f}\u{20e3}x", "©\u{fe0e}2", "x\tv\u{304}\t", "\u{600}a\u{301}b",
        "x❤\u{fe0f}y", "x𐐀b", "a\u{200d}A", "👍🏽z", "Ж👩‍💻z", "v\u{304}x\u{308}>"];
    for text in samples { partitions(text, text, &mut vec![], &mut c); }
    println!("{} exhaustive strings: {c:?}", samples.len());
    // Extra long cases: one cluster, RI parity, real font changes among marks.
    for s in [format!("a{}b", "\u{301}".repeat(100_000)), "🇯🇵🇨".repeat(8192), UNIT.repeat(32768)] {
        for batch in [usize::MAX, 3] {
            let runs: Vec<_> = s.chars().enumerate().map(|(i, ch)| run(i/batch%3, ch.len_utf8())).collect();
            check(&s, &runs, &mut c);
        }
    }
    println!("Including long cases: {c:?}");
    // Use the Unicode test suite's expected clusters, independent of the iterator.
    let mut skipped = 0;
    let tests = data::TEST_SAME.iter().copied().chain(data::TEST_DIFF.iter().map(|&(s, g, _)| (s, g)));
    for (s, clusters) in tests {
        // CRLF never reaches layout_line_without_separators: CR ends its segment.
        if s.contains("\r\n") { skipped += 1; continue; }
        assert!(s.graphemes(true).eq(clusters.iter().copied()));
        let dense: Vec<_> = s.chars().map(|ch| run(0, ch.len_utf8())).collect();
        check(s, &dense, &mut c);
        for (i, _) in s.char_indices().skip(1) {
            check(s, &[run(1, i), run(1, s.len()-i)], &mut c);
        }
    }
    println!("Unicode 18.0 rows: {}, CRLF excluded: {skipped}; total: {c:?}", data::TEST_SAME.len()+data::TEST_DIFF.len());
    // Vary stride independently of cluster size, including sparse successive
    // boundaries in RI, ZWJ and Indic sequences where left context matters.
    for unit in ["🇯🇵🇨", "क्षि", "🧑🏻‍🎤", "\u{600}v\u{304}x", "\u{301}", "🇯🇵🏳️‍🌈🏴🇺🇳🇨"] {
        let s = unit.repeat(4096);
        for stride in [2, 3, 5, 8, 13, 233] {
            let mut runs = vec![];
            for (i, ch) in s.chars().enumerate() {
                if i % stride == 0 { runs.push(run(0, 0)); }
                runs.last_mut().unwrap().len += ch.len_utf8();
            }
            check(&s, &runs, &mut c);
        }
    }
    println!("Including stride cases: {c:?}");
}

const UNIT: &str = "café مرحبا 中文 👋 v\u{304}"; // 32 UTF-8 bytes
fn measure(mode: &str, name: &str, text: &str, runs: &[FontRun]) {
    let mut counts = Counts::default();
    check(text, runs, &mut counts);
    let cases: &[(&str, for<'a> fn(&str, &'a [FontRun]) -> Cow<'a, [FontRun]>)] = &[
        ("A", grapheme_aligned_runs),
        #[cfg(compare)] ("B", candidate),
    ];
    let time = |f: for<'a> fn(&str, &'a [FontRun]) -> Cow<'a, [FontRun]>, n: usize| {
        let start = Instant::now();
        for _ in 0..n { drop(black_box(f(black_box(text), black_box(runs)))); }
        start.elapsed().as_nanos() as f64 / n as f64
    };
    let reps: usize = match mode { "smoke" => 1, "quick" => 3, "measure" => 21, _ => unreachable!() };
    let batches: Vec<_> = cases.iter().map(|&(_, f)| if reps == 1 { 1 } else {
        let target_ns = if reps == 3 { 100_000.0 } else { 1_000_000.0 };
        let mut n = 1;
        while n < 262144 && time(f,n)*(n as f64) < target_ns { n *= 2; }
        n
    }).collect();
    let mut samples = vec![vec![]; cases.len()];
    for rep in 0..reps {
        for offset in 0..cases.len() {
            let i = (offset + rep) % cases.len();
            samples[i].push(time(cases[i].1, batches[i]));
        }
    }
    for (i, times) in samples.iter_mut().enumerate() {
        times.sort_by(f64::total_cmp);
        println!("{} {name:<18} {:>8} {:>7}  {} {:>6} {:>12.2} {:>12.2} {:>12.2} {:>12.2}",
            cases[i].0, text.len(), runs.len(), if counts.borrowed == 1 { 'B' } else { 'O' }, batches[i],
            times[0], times[reps/2], times[(reps*95).div_ceil(100)-1], times[reps-1]);
    }
}

fn bench(mode: &str) {
    println!("  case                  bytes    runs cow batch       min_ns    median_ns       p95_ns       max_ns");
    let mixed = "café مرحبا 中文 👋 ";
    measure(mode, "styled-mixed", &mixed.repeat(64), &[run(0, mixed.len()); 64]);
    measure(mode, "styled-decorated", &"abcdefgh".repeat(400), &[run(0, 8); 400]);
    let tail = format!("{}é", "a".repeat(65_534));
    measure(mode, "chars-ascii-tail", &tail, &tail.chars().map(|c| run(0, c.len_utf8())).collect::<Vec<_>>());
    measure(mode, "words-ascii-tail", &tail, &vec![run(0, 8); 8192]);
    measure(mode, "macron", "v\u{304}v", &[run(0, 1), run(0, 3)]);
    assert_eq!(UNIT.len(), 32);
    for ki in [4, 64, 1024] {
        let s = UNIT.repeat(ki * 32);
        let len = s.len();
        for (name, split) in [("early", 3), ("late-aligned", len-3), ("late-mark", len-2)] {
            measure(mode, name, &s, &[run(0, split), run(0, len-split)]);
        }
        measure(mode, "64-aligned", &s, &[run(0, len/64); 64]);
        measure(mode, "dense", &s, &s.chars().map(|ch| run(0, ch.len_utf8())).collect::<Vec<_>>());
        if ki == 1024 {
            measure(mode, "single", &s, &[run(0, len)]);
            measure(mode, "two-fonts", &s, &[run(0, len-2), run(1, 2)]);
            measure(mode, "ascii", &"a".repeat(len), &[run(0, len-3), run(0, 3)]);
            measure(mode, "non-ascii-tail", &format!("{}éz", "a".repeat(len-3)), &[run(0, len-3), run(0, 3)]);
            measure(mode, "flags-16k", &"🇯🇵".repeat(8192), &vec![run(0, 4); 16384]);
            measure(mode, "flags-8k", &"🇯🇵".repeat(8192), &vec![run(0, 8); 8192]);
            measure(mode, "marks-100k", &format!("a{}", "\u{301}".repeat(100_000)), &[run(0, 1), run(0, 200_000)]);
            measure(mode, "marks-100k-end", &format!("a{}", "\u{301}".repeat(100_000)), &[run(0, 199_999), run(0, 2)]);
        }
    }
}

fn main() {
    match std::env::args().nth(1).unwrap().as_str() {
        "check" => verify(),
        mode => bench(mode),
    }
}
