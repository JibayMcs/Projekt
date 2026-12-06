//! Pure CPU parsers of subtitle files, used by `texture.subtitles`: SubRip (`.srt`) and
//! LRC lyrics (`.lrc`). No GPU, no clock: text in, sorted phrases out.

use std::path::{Path, PathBuf};

/// One phrase to display from `start` (included) to `end` (excluded), in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// Format of a subtitle file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Srt,
    Lrc,
}

impl Format {
    /// From the extension of `path`; any other extension is guessed from the content.
    pub fn detect(path: &str, content: &str) -> Format {
        let lower = path.trim().to_lowercase();
        if lower.ends_with(".srt") {
            Format::Srt
        } else if lower.ends_with(".lrc") {
            Format::Lrc
        } else if content.contains("-->") {
            Format::Srt
        } else {
            Format::Lrc
        }
    }
}

/// Parses `content` (the whole file) in the given format. `max_duration` is the longest a phrase
/// lasts in an LRC file, which only knows where a line starts.
pub fn parse(content: &str, format: Format, max_duration: f64) -> Result<Vec<Cue>, String> {
    let cues = match format {
        Format::Srt => parse_srt(content)?,
        Format::Lrc => parse_lrc(content, max_duration),
    };
    if cues.is_empty() && !content.trim().is_empty() {
        return Err(projekt_i18n::t!("engine.subtitles.no_cue"));
    }
    Ok(cues)
}

/// Text without BOM, with `\n` line ends.
fn normalize(content: &str) -> String {
    content.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n")
}

/// Seconds of `[hh:]mm:ss[,.]fraction` (any number of decimals).
pub fn parse_timestamp(text: &str) -> Option<f64> {
    let text = text.trim();
    let (clock, fraction) = match text.find([',', '.']) {
        Some(i) => (&text[..i], &text[i + 1..]),
        None => (text, ""),
    };
    if !fraction.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut seconds = 0.0;
    let parts: Vec<&str> = clock.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    for part in &parts {
        if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        seconds = seconds * 60.0 + part.parse::<f64>().ok()?;
    }
    if !fraction.is_empty() {
        seconds += format!("0.{fraction}").parse::<f64>().ok()?;
    }
    Some(seconds)
}

/// Removes `<i>`-style HTML tags and `{\an8}`-style ASS overrides.
fn strip_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' => {
                // Only a real tag (`<i>`, `</b>`, `<font ...>`): a lone `<` is text.
                let rest: String = chars.clone().take_while(|&x| x != '>').collect();
                let closed = chars.clone().any(|x| x == '>');
                let is_tag = rest.chars().next().is_some_and(|x| x.is_ascii_alphabetic() || x == '/');
                if closed && is_tag {
                    for x in chars.by_ref() {
                        if x == '>' {
                            break;
                        }
                    }
                } else {
                    out.push(c);
                }
            }
            '{' if chars.peek() == Some(&'\\') => {
                for x in chars.by_ref() {
                    if x == '}' {
                        break;
                    }
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// SubRip: blocks separated by blank lines, each with an optional index, a
/// `hh:mm:ss,mmm --> hh:mm:ss,mmm` line (the position after the times is ignored) and the text
/// on one or more lines. Blocks without `-->` are skipped; a malformed time is an error.
pub fn parse_srt(content: &str) -> Result<Vec<Cue>, String> {
    let text = normalize(content);
    let mut cues = Vec::new();
    let mut block: Vec<&str> = Vec::new();
    let mut number = 0usize;
    let mut flush = |block: &mut Vec<&str>, cues: &mut Vec<Cue>| -> Result<(), String> {
        if block.is_empty() {
            return Ok(());
        }
        number += 1;
        let Some(at) = block.iter().position(|l| l.contains("-->")) else {
            block.clear();
            return Ok(());
        };
        let (from, to) = block[at].split_once("-->").expect("checked above");
        let to = to.split_whitespace().next().unwrap_or("");
        let (Some(start), Some(end)) = (parse_timestamp(from), parse_timestamp(to)) else {
            return Err(projekt_i18n::t!("engine.subtitles.bad_time", n = number, line = block[at].trim()));
        };
        let body = block[at + 1..].iter().map(|l| strip_markup(l.trim_end())).collect::<Vec<_>>().join("\n");
        let body = body.trim_matches('\n').to_string();
        if end > start && !body.trim().is_empty() {
            cues.push(Cue { start, end, text: body });
        }
        block.clear();
        Ok(())
    };
    for line in text.split('\n') {
        if line.trim().is_empty() {
            flush(&mut block, &mut cues)?;
        } else {
            block.push(line);
        }
    }
    flush(&mut block, &mut cues)?;
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    Ok(cues)
}

/// LRC: `[mm:ss.xx]text` lines (several time tags per line allowed, `[ar:...]` style metadata and
/// `<mm:ss.xx>` word timings ignored). A line ends where the next one starts, or after
/// `max_duration` seconds. A line without text only ends the previous one.
pub fn parse_lrc(content: &str, max_duration: f64) -> Vec<Cue> {
    let text = normalize(content);
    let max_duration = max_duration.max(0.001);
    let mut lines: Vec<(f64, String)> = Vec::new();
    for raw in text.split('\n') {
        let mut rest = raw.trim_start();
        let mut times = Vec::new();
        while let Some(tag) = rest.strip_prefix('[') {
            let Some(close) = tag.find(']') else { break };
            match parse_timestamp(&tag[..close]) {
                Some(t) => times.push(t),
                // Metadata tag (`[ti:Title]`): it is not a time, stop reading tags.
                None if times.is_empty() => break,
                None => {}
            }
            rest = tag[close + 1..].trim_start();
        }
        if times.is_empty() {
            continue;
        }
        let words = strip_word_times(rest);
        let words = words.trim().to_string();
        for t in times {
            lines.push((t, words.clone()));
        }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut cues = Vec::new();
    for (i, (start, words)) in lines.iter().enumerate() {
        if words.is_empty() {
            continue;
        }
        let limit = start + max_duration;
        let end = match lines[i + 1..].iter().find(|(t, _)| *t > *start) {
            Some((next, _)) => next.min(limit),
            None => limit,
        };
        cues.push(Cue { start: *start, end, text: words.clone() });
    }
    cues
}

/// Removes the `<mm:ss.xx>` timings of the enhanced LRC format.
fn strip_word_times(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('>') {
            Some(j) if parse_timestamp(&after[..j]).is_some() => rest = &after[j + 1..],
            _ => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

// ------------------------------------------------------------------------------------------
// Writing and editing (the subtitles editor and the MCP tool)
// ------------------------------------------------------------------------------------------

/// Shortest phrase the editing operations produce (seconds).
pub const MIN_DURATION: f64 = 0.01;

/// Whole milliseconds of `t` (never negative).
fn millis(t: f64) -> u64 {
    (t.max(0.0) * 1000.0).round() as u64
}

/// `hh:mm:ss,mmm`, the time of an SRT block.
pub fn timestamp_srt(t: f64) -> String {
    let ms = millis(t);
    format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// `mm:ss.mmm`, the time of an LRC line (minutes go beyond 59 rather than adding hours).
pub fn timestamp_lrc(t: f64) -> String {
    let ms = millis(t);
    format!("{:02}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

/// What a rewrite keeps of the original text: BOM, line ends and, for LRC, the metadata lines
/// (`[ti:...]`, `[ar:...]`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub bom: bool,
    pub crlf: bool,
    pub header: Vec<String>,
}

impl Style {
    pub fn of(original: &str, format: Format) -> Style {
        let mut header = Vec::new();
        if format == Format::Lrc {
            for line in normalize(original).split('\n') {
                let line = line.trim();
                let Some(tag) = line.strip_prefix('[') else { continue };
                if let Some(close) = tag.find(']')
                    && parse_timestamp(&tag[..close]).is_none()
                {
                    header.push(line.to_string());
                }
            }
        }
        Style { bom: original.starts_with('\u{feff}'), crlf: original.contains("\r\n"), header }
    }
}

/// The phrases sorted by start (stable).
fn sorted(cues: &[Cue]) -> Vec<&Cue> {
    let mut v: Vec<&Cue> = cues.iter().collect();
    v.sort_by(|a, b| a.start.total_cmp(&b.start));
    v
}

/// The text of a file with these phrases, in `format`, keeping the style of `original` (the text
/// the phrases were read from, possibly empty). Reading the result again gives the same phrases
/// (to the millisecond). Markup tags the reader removes (`<i>`) are not written back, and an LRC
/// line holds one line of text: line breaks become spaces.
pub fn write(original: &str, cues: &[Cue], format: Format) -> String {
    let style = Style::of(original, format);
    let mut lines: Vec<String> = Vec::new();
    match format {
        Format::Srt => {
            let mut n = 0;
            for c in sorted(cues) {
                let body: Vec<&str> = c.text.lines().filter(|l| !l.trim().is_empty()).collect();
                if body.is_empty() {
                    continue;
                }
                n += 1;
                lines.push(n.to_string());
                lines.push(format!("{} --> {}", timestamp_srt(c.start), timestamp_srt(c.end)));
                lines.extend(body.iter().map(|l| l.trim_end().to_string()));
                lines.push(String::new());
            }
        }
        Format::Lrc => {
            lines.extend(style.header.iter().cloned());
            let list: Vec<&Cue> = sorted(cues).into_iter().filter(|c| !c.text.trim().is_empty()).collect();
            for (i, c) in list.iter().enumerate() {
                let text = c.text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
                lines.push(format!("[{}]{text}", timestamp_lrc(c.start)));
                // A line ends where the next starts: an empty line marks any other end.
                let joined = list.get(i + 1).is_some_and(|next| millis(next.start) <= millis(c.end));
                if !joined {
                    lines.push(format!("[{}]", timestamp_lrc(c.end)));
                }
            }
        }
    }
    let eol = if style.crlf { "\r\n" } else { "\n" };
    let mut out = String::new();
    if style.bom {
        out.push('\u{feff}');
    }
    for l in &lines {
        out.push_str(l);
        out.push_str(eol);
    }
    out
}

/// Sorts the phrases by start (stable) and returns the new index of the phrase `selected`.
pub fn order_by_start(cues: &mut Vec<Cue>, selected: Option<usize>) -> Option<usize> {
    let mut order: Vec<usize> = (0..cues.len()).collect();
    order.sort_by(|&a, &b| cues[a].start.total_cmp(&cues[b].start));
    let sorted: Vec<Cue> = order.iter().map(|&i| cues[i].clone()).collect();
    *cues = sorted;
    selected.and_then(|s| order.iter().position(|&i| i == s))
}

/// Moves phrase `i` so that it starts at `start`, keeping its duration (not before 0).
pub fn move_cue(cues: &mut [Cue], i: usize, start: f64) {
    let c = &mut cues[i];
    let duration = (c.end - c.start).max(MIN_DURATION);
    c.start = start.max(0.0);
    c.end = c.start + duration;
}

/// Sets the start of phrase `i`. A start after the end carries the end along (same duration, at
/// least [`MIN_DURATION`]) instead of making a negative duration.
pub fn set_start(cues: &mut [Cue], i: usize, start: f64) {
    let c = &mut cues[i];
    let duration = (c.end - c.start).max(MIN_DURATION);
    c.start = start.max(0.0);
    if c.end < c.start + MIN_DURATION {
        c.end = c.start + duration;
    }
}

/// Sets the end of phrase `i`, never closer than [`MIN_DURATION`] to its start.
pub fn set_end(cues: &mut [Cue], i: usize, end: f64) {
    let c = &mut cues[i];
    c.end = end.max(c.start + MIN_DURATION);
}

/// Shifts the end of phrase `i` by `delta` seconds (negative: shorter).
pub fn nudge_end(cues: &mut [Cue], i: usize, delta: f64) {
    let end = cues[i].end + delta;
    set_end(cues, i, end);
}

/// Shifts every phrase by `delta` seconds; the shift is limited so that no phrase starts before
/// 0. Returns the shift really applied.
pub fn shift_all(cues: &mut [Cue], delta: f64) -> f64 {
    let first = cues.iter().map(|c| c.start).fold(f64::INFINITY, f64::min);
    let delta = if first.is_finite() { delta.max(-first) } else { 0.0 };
    for c in cues {
        c.start += delta;
        c.end += delta;
    }
    delta
}

/// `t` brought to the nearest multiple of `step` (no change without a step).
pub fn snap(t: f64, step: Option<f64>) -> f64 {
    match step {
        Some(s) if s > 0.0 => (t / s).round() * s,
        _ => t,
    }
}

/// Live tapping: the phrases are re-timed one after the other from marks given during playback.
/// A first mark sets the start of the next phrase, a second one (or the release of the key) its
/// end; a start mark while a phrase is still open ends it there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tap {
    /// Next phrase to start.
    pub next: usize,
    /// Phrase started and not ended yet.
    pub open: Option<usize>,
}

impl Tap {
    /// Starts at the first phrase.
    pub fn from(next: usize) -> Tap {
        Tap { next, open: None }
    }

    /// Marks the start of the next phrase at `t`. False when every phrase was tapped.
    pub fn start(&mut self, cues: &mut [Cue], t: f64) -> bool {
        if let Some(o) = self.open.take() {
            set_end(cues, o, t);
        }
        if self.next >= cues.len() {
            return false;
        }
        set_start(cues, self.next, t);
        self.open = Some(self.next);
        self.next += 1;
        true
    }

    /// Marks the end of the open phrase at `t` (nothing if none is open).
    pub fn end(&mut self, cues: &mut [Cue], t: f64) {
        if let Some(o) = self.open.take() {
            set_end(cues, o, t);
        }
    }

    /// One key for both marks: starts the next phrase, or ends the open one.
    pub fn toggle(&mut self, cues: &mut [Cue], t: f64) {
        if self.open.is_some() {
            self.end(cues, t);
        } else {
            self.start(cues, t);
        }
    }
}

/// Change of one phrase asked from outside (MCP): absent fields stay as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CueEdit {
    /// Index of the phrase, from 0, in start order.
    pub index: usize,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub text: Option<String>,
}

/// Applies `edits` (indexes refer to the phrases as they are before any edit), then shifts every
/// phrase by `shift` seconds. Strict: an unknown index, a negative time, an end not after the start
/// or an empty text refuses the whole request and changes nothing.
pub fn apply_edits(cues: &mut Vec<Cue>, edits: &[CueEdit], shift: Option<f64>) -> Result<(), String> {
    let mut next = cues.clone();
    for e in edits {
        let Some(c) = next.get_mut(e.index) else {
            return Err(projekt_i18n::t!("engine.subtitles.bad_index", index = e.index, count = cues.len()));
        };
        let (start, end) = (e.start.unwrap_or(c.start), e.end.unwrap_or(c.end));
        if !start.is_finite() || !end.is_finite() || start < 0.0 || end - start < MIN_DURATION {
            return Err(projekt_i18n::t!("engine.subtitles.bad_times", index = e.index));
        }
        if e.text.as_ref().is_some_and(|t| t.trim().is_empty()) {
            return Err(projekt_i18n::t!("engine.subtitles.empty_text", index = e.index));
        }
        c.start = start;
        c.end = end;
        if let Some(t) = &e.text {
            c.text = t.clone();
        }
    }
    if let Some(s) = shift {
        if !s.is_finite() {
            return Err(projekt_i18n::t!("engine.subtitles.bad_shift"));
        }
        shift_all(&mut next, s);
    }
    order_by_start(&mut next, None);
    *cues = next;
    Ok(())
}

/// A subtitle file read in memory, to be rewritten with its style.
#[derive(Clone, Debug)]
pub struct Document {
    pub path: PathBuf,
    pub format: Format,
    /// The text as read (or as last written): the style of the rewrite.
    pub original: String,
    pub cues: Vec<Cue>,
}

impl Document {
    /// Reads `file` (project-relative if `folder` is given). `max_duration`: see [`parse`].
    pub fn load(file: &str, folder: Option<&Path>, max_duration: f64) -> Result<Document, String> {
        if file.trim().is_empty() {
            return Err(projekt_i18n::t!("engine.subtitles.no_file"));
        }
        let path = crate::files::resolve_path(file, folder);
        let bytes = std::fs::read(&path).map_err(|e| projekt_i18n::t!("engine.subtitles.unreadable", path = path.display(), e = e))?;
        let original = String::from_utf8_lossy(&bytes).into_owned();
        let format = Format::detect(file, &original);
        let cues = parse(&original, format, max_duration)
            .map_err(|e| projekt_i18n::t!("engine.subtitles.invalid", path = path.display(), e = e))?;
        Ok(Document { path, format, original, cues })
    }

    /// The file text for the current phrases.
    pub fn text(&self) -> String {
        write(&self.original, &self.cues, self.format)
    }

    /// Path of the backup made before the first rewrite (`paroles.srt.bak`).
    pub fn backup_path(&self) -> PathBuf {
        let mut name = self.path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
        name.push(".bak");
        self.path.with_file_name(name)
    }

    /// Rewrites the file in UTF-8, keeping a `.bak` copy of the file as it was before the first
    /// rewrite (an existing backup is never overwritten).
    pub fn save(&mut self) -> Result<(), String> {
        let backup = self.backup_path();
        if self.path.exists() && !backup.exists() {
            std::fs::copy(&self.path, &backup)
                .map_err(|e| projekt_i18n::t!("engine.subtitles.cannot_backup", path = backup.display(), e = e))?;
        }
        let text = self.text();
        std::fs::write(&self.path, &text)
            .map_err(|e| projekt_i18n::t!("engine.subtitles.cannot_write", path = self.path.display(), e = e))?;
        self.original = text;
        Ok(())
    }
}

/// Reads `file`, applies `edits` and `shift` (see [`apply_edits`]) and rewrites it when there is
/// something to change, with the `.bak` of [`Document::save`]. Returns the document as it is
/// afterwards.
pub fn edit_file(file: &str, folder: Option<&Path>, max_duration: f64, edits: &[CueEdit], shift: Option<f64>) -> Result<Document, String> {
    let mut doc = Document::load(file, folder, max_duration)?;
    if !edits.is_empty() || shift.is_some() {
        apply_edits(&mut doc.cues, edits, shift)?;
        doc.save()?;
    }
    Ok(doc)
}

/// [`edit_file`] for the file of a `texture.subtitles` node of `graph` (its `file` and
/// `max_duration` parameters); `folder` is the folder of the project file.
pub fn edit_node_file(
    graph: &projekt_graph::Graph,
    node: projekt_graph::NodeId,
    folder: Option<&Path>,
    edits: &[CueEdit],
    shift: Option<f64>,
) -> Result<Document, String> {
    use projekt_graph::ParamValue;
    let n = graph.node(node).ok_or_else(|| format!("node {} not found", node.0))?;
    let file = match n.params.get("file") {
        Some(ParamValue::Text(t)) => t.clone(),
        _ => String::new(),
    };
    let max_duration = match n.params.get("max_duration") {
        Some(ParamValue::Float(v)) => f64::from(*v),
        _ => 5.0,
    };
    edit_file(&file, folder, max_duration, edits, shift)
}

impl Document {
    /// The phrases as JSON for the MCP: `file`, `format`, `count`, `cues` (index, start, end, text).
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "file": self.path.display().to_string(),
            "format": if self.format == Format::Srt { "srt" } else { "lrc" },
            "count": self.cues.len(),
            "cues": self.cues.iter().enumerate()
                .map(|(i, c)| serde_json::json!({"index": i, "start": c.start, "end": c.end, "text": c.text}))
                .collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    #[test]
    fn timestamps_with_two_or_three_decimals() {
        approx(parse_timestamp("00:01:02,500").unwrap(), 62.5);
        approx(parse_timestamp("01:02.50").unwrap(), 62.5);
        approx(parse_timestamp("01:02.5").unwrap(), 62.5);
        approx(parse_timestamp("01:02.125").unwrap(), 62.125);
        approx(parse_timestamp("1:00:00.00").unwrap(), 3600.0);
        approx(parse_timestamp("75:00").unwrap(), 4500.0);
        assert!(parse_timestamp("ar:Artist").is_none());
        assert!(parse_timestamp("12").is_none());
        assert!(parse_timestamp("00:xx.00").is_none());
    }

    #[test]
    fn srt_with_bom_crlf_accents_and_multiline() {
        let srt = "\u{feff}1\r\n00:00:01,000 --> 00:00:03,500\r\nL’été déjà là,\r\nc’est l’« œuvre » !\r\n\r\n2\r\n00:00:04,000 --> 00:00:05,250\r\nSecond\r\n\r\n";
        let cues = parse_srt(srt).unwrap();
        assert_eq!(cues.len(), 2);
        approx(cues[0].start, 1.0);
        approx(cues[0].end, 3.5);
        assert_eq!(cues[0].text, "L’été déjà là,\nc’est l’« œuvre » !");
        approx(cues[1].start, 4.0);
        approx(cues[1].end, 5.25);
        assert_eq!(cues[1].text, "Second");
    }

    #[test]
    fn srt_tolerates_blank_runs_missing_indexes_dots_markup_and_order() {
        let srt = "\n\n\n00:00:10.00 --> 00:00:12.00 X1:0 X2:5\n<i>Tard</i>\n{\\an8}haut\n\n\n\n5\n00:00:01,5 --> 00:00:02,5\nTôt\n\nnote perdue\n";
        let cues = parse_srt(srt).unwrap();
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "Tôt");
        approx(cues[0].start, 1.5);
        assert_eq!(cues[1].text, "Tard\nhaut");
        approx(cues[1].end, 12.0);
    }

    #[test]
    fn srt_bad_time_is_an_error_and_empty_file_is_fine() {
        assert!(parse_srt("1\n00:00:xx --> 00:00:03,000\ntexte\n").is_err());
        assert_eq!(parse("", Format::Srt, 5.0).unwrap(), vec![]);
        assert_eq!(parse("  \r\n\r\n", Format::Lrc, 5.0).unwrap(), vec![]);
        assert!(parse("juste du texte", Format::Srt, 5.0).is_err());
    }

    #[test]
    fn lrc_ends_at_next_line_or_max_duration() {
        let lrc = "\u{feff}[ti:Chanson]\r\n[ar:Artiste]\r\n[00:01.00]Première\r\n[00:03.50]Deuxième ligne\r\n[00:20.25]Dernière\r\n";
        let cues = parse_lrc(lrc, 4.0);
        assert_eq!(cues.len(), 3);
        assert_eq!(cues[0].text, "Première");
        approx(cues[0].start, 1.0);
        approx(cues[0].end, 3.5);
        approx(cues[1].end, 7.5);
        approx(cues[2].start, 20.25);
        approx(cues[2].end, 24.25);
    }

    #[test]
    fn lrc_blank_line_ends_previous_and_multiple_tags_repeat() {
        let lrc = "[00:01.000]Refrain\n[00:02.000]\n[00:05.00][00:10.00]Encore, l’été\n[00:11.5]<00:11.50>mot <00:12.00>à mot\n";
        let cues = parse_lrc(lrc, 30.0);
        assert_eq!(cues.len(), 4);
        approx(cues[0].end, 2.0);
        assert_eq!(cues[1].text, "Encore, l’été");
        approx(cues[1].end, 10.0);
        approx(cues[2].start, 10.0);
        approx(cues[2].end, 11.5);
        assert_eq!(cues[3].text, "mot à mot");
    }

    #[test]
    fn format_is_detected_from_extension_then_content() {
        assert_eq!(Format::detect("a/B.SRT", ""), Format::Srt);
        assert_eq!(Format::detect("a.lrc", "00:00:01,000 --> 00:00:02,000"), Format::Lrc);
        assert_eq!(Format::detect("a.txt", "00:00:01,000 --> 00:00:02,000"), Format::Srt);
        assert_eq!(Format::detect("a.txt", "[00:01.00]x"), Format::Lrc);
    }

    fn cue(start: f64, end: f64, text: &str) -> Cue {
        Cue { start, end, text: text.into() }
    }

    fn lyrics() -> Vec<Cue> {
        vec![cue(1.0, 2.5, "un"), cue(3.0, 4.0, "deux\nlignes"), cue(4.0, 7.0, "trois")]
    }

    #[test]
    fn srt_round_trip_keeps_phrases_bom_and_crlf() {
        let original = "\u{feff}1\r\n00:00:01,000 --> 00:00:03,500\r\nL’été déjà là,\r\nc’est l’« œuvre » !\r\n\r\n2\r\n00:01:04,250 --> 00:01:05,000\r\nSecond\r\n\r\n";
        let cues = parse_srt(original).unwrap();
        let text = write(original, &cues, Format::Srt);
        assert!(text.starts_with('\u{feff}'));
        assert!(text.contains("\r\n") && !text.replace("\r\n", "").contains('\n'));
        assert_eq!(parse_srt(&text).unwrap(), cues);
        // Nothing changed: the text is the same.
        assert_eq!(text, original);
    }

    #[test]
    fn srt_round_trip_after_a_change() {
        let original = "1\n00:00:01,000 --> 00:00:02,500\nun\n\n2\n00:00:03,000 --> 00:00:04,000\ndeux\n";
        let mut cues = parse_srt(original).unwrap();
        set_end(&mut cues, 0, 2.75);
        move_cue(&mut cues, 1, 3.125);
        let text = write(original, &cues, Format::Srt);
        let again = parse_srt(&text).unwrap();
        assert_eq!(again, cues);
        assert!(text.contains("00:00:01,000 --> 00:00:02,750") && text.contains("00:00:03,125 --> 00:00:04,125"));
        assert!(!text.contains('\r') && !text.starts_with('\u{feff}'));
    }

    #[test]
    fn lrc_round_trip_keeps_header_and_ends() {
        let original = "[ti:Chanson]\n[ar:Artiste]\n[00:01.000]Première\n[00:03.500]Deuxième\n[00:05.000]\n[00:20.250]Dernière\n";
        let cues = parse_lrc(original, 4.0);
        assert_eq!(cues.len(), 3);
        let text = write(original, &cues, Format::Lrc);
        assert!(text.starts_with("[ti:Chanson]\n[ar:Artiste]\n"));
        // The same phrases come back, even with another `max_duration`.
        assert_eq!(parse_lrc(&text, 4.0), cues);
        assert_eq!(parse_lrc(&text, 30.0), cues);
        // Joined phrases need no end line.
        assert!(text.contains("[00:01.000]Première\n[00:03.500]Deuxième\n"));
    }

    #[test]
    fn lrc_multiline_text_becomes_one_line() {
        let text = write("", &lyrics(), Format::Lrc);
        let back = parse_lrc(&text, 5.0);
        assert_eq!(back[1].text, "deux lignes");
        assert_eq!((back[1].start, back[1].end), (3.0, 4.0));
        assert_eq!(back.len(), 3);
    }

    #[test]
    fn write_sorts_and_numbers_srt_blocks() {
        let cues = vec![cue(5.0, 6.0, "b"), cue(1.0, 2.0, "a")];
        let text = write("", &cues, Format::Srt);
        assert!(text.starts_with("1\n00:00:01,000 --> 00:00:02,000\na\n\n2\n"));
        assert_eq!(timestamp_srt(3725.5), "01:02:05,500");
        assert_eq!(timestamp_lrc(3725.5), "62:05.500");
    }

    #[test]
    fn moving_keeps_the_duration_and_stays_positive() {
        let mut c = lyrics();
        move_cue(&mut c, 0, 10.0);
        assert_eq!((c[0].start, c[0].end), (10.0, 11.5));
        move_cue(&mut c, 0, -4.0);
        assert_eq!((c[0].start, c[0].end), (0.0, 1.5));
    }

    #[test]
    fn stretching_never_makes_a_negative_duration() {
        let mut c = lyrics();
        set_end(&mut c, 0, 0.2);
        assert_eq!(c[0].end, 1.0 + MIN_DURATION);
        nudge_end(&mut c, 1, -100.0);
        assert!((c[1].end - (3.0 + MIN_DURATION)).abs() < 1e-12);
        nudge_end(&mut c, 2, 0.1);
        assert!((c[2].end - 7.1).abs() < 1e-12);
        // A start after the end carries the end along.
        set_start(&mut c, 0, 9.0);
        assert_eq!(c[0].start, 9.0);
        assert!(c[0].end >= 9.0 + MIN_DURATION);
        // A start before the end keeps the end.
        set_start(&mut c, 2, 4.5);
        assert_eq!((c[2].start, c[2].end), (4.5, 7.1));
        for x in &c {
            assert!(x.end > x.start);
        }
    }

    #[test]
    fn global_shift_cannot_go_before_zero() {
        let mut c = lyrics();
        assert_eq!(shift_all(&mut c, 0.5), 0.5);
        assert_eq!((c[0].start, c[2].end), (1.5, 7.5));
        assert_eq!(shift_all(&mut c, -10.0), -1.5);
        assert_eq!((c[0].start, c[0].end, c[2].end), (0.0, 1.5, 6.0));
        assert_eq!(shift_all(&mut [], 3.0), 0.0);
    }

    #[test]
    fn snapping_to_a_grid() {
        assert_eq!(snap(1.26, Some(0.25)), 1.25);
        assert_eq!(snap(1.4, Some(0.25)), 1.5);
        assert_eq!(snap(1.26, None), 1.26);
    }

    #[test]
    fn sorting_follows_the_selection() {
        let mut c = vec![cue(5.0, 6.0, "b"), cue(1.0, 2.0, "a"), cue(3.0, 4.0, "m")];
        assert_eq!(order_by_start(&mut c, Some(0)), Some(2));
        assert_eq!(c.iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["a", "m", "b"]);
    }

    #[test]
    fn tap_retimes_phrases_one_after_the_other() {
        let mut c = lyrics();
        let mut tap = Tap::default();
        // Key held: start, then end on release.
        assert!(tap.start(&mut c, 10.0));
        tap.end(&mut c, 11.0);
        assert_eq!((c[0].start, c[0].end), (10.0, 11.0));
        // Second phrase: the end of the first is not needed, the next start closes the open one.
        assert!(tap.start(&mut c, 12.0));
        assert!(tap.start(&mut c, 14.0));
        assert_eq!((c[1].start, c[1].end), (12.0, 14.0));
        assert_eq!(c[2].start, 14.0);
        // One key for both marks.
        tap.toggle(&mut c, 15.5);
        assert_eq!((c[2].start, c[2].end), (14.0, 15.5));
        // Nothing left to tap.
        assert!(!tap.start(&mut c, 20.0));
        assert_eq!(tap.open, None);
        // A release before the start keeps a positive duration.
        let mut tap = Tap::from(0);
        tap.start(&mut c, 30.0);
        tap.end(&mut c, 29.0);
        assert!(c[0].end > c[0].start);
    }

    #[test]
    fn external_edits_are_strict_and_atomic() {
        let mut c = lyrics();
        let edits = [CueEdit { index: 0, end: Some(3.0), ..Default::default() }, CueEdit { index: 2, start: Some(5.0), text: Some("fin".into()), ..Default::default() }];
        apply_edits(&mut c, &edits, Some(1.0)).unwrap();
        assert_eq!((c[0].start, c[0].end), (2.0, 4.0));
        assert_eq!((c[2].start, c[2].end, c[2].text.as_str()), (6.0, 8.0, "fin"));
        let before = c.clone();
        let bad = [CueEdit { index: 0, start: Some(9.0), ..Default::default() }];
        assert!(apply_edits(&mut c, &bad, None).is_err());
        let bad = [CueEdit { index: 1, end: Some(5.0), ..Default::default() }, CueEdit { index: 7, ..Default::default() }];
        assert!(apply_edits(&mut c, &bad, None).is_err());
        assert!(apply_edits(&mut c, &[CueEdit { index: 0, text: Some("  ".into()), ..Default::default() }], None).is_err());
        assert_eq!(c, before);
    }

    #[test]
    fn document_saves_with_a_backup_made_once() {
        let dir = std::env::temp_dir().join(format!("projekt-subtitles-{}-{}", std::process::id(), line!()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("paroles.srt");
        let original = "1\n00:00:01,000 --> 00:00:02,000\nÉté\n";
        std::fs::write(&file, original).unwrap();
        let mut doc = Document::load("paroles.srt", Some(&dir), 5.0).unwrap();
        set_end(&mut doc.cues, 0, 2.5);
        doc.save().unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("paroles.srt.bak")).unwrap(), original);
        set_end(&mut doc.cues, 0, 3.0);
        doc.save().unwrap();
        // The backup keeps the very first version.
        assert_eq!(std::fs::read_to_string(dir.join("paroles.srt.bak")).unwrap(), original);
        let reread = Document::load("paroles.srt", Some(&dir), 5.0).unwrap();
        assert_eq!(reread.cues, vec![cue(1.0, 3.0, "Été")]);
        assert!(Document::load("", Some(&dir), 5.0).is_err());
        assert!(Document::load("absent.srt", Some(&dir), 5.0).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
