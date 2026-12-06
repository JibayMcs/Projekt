//! Pure CPU parsers of subtitle files, used by `texture.subtitles`: SubRip (`.srt`) and
//! LRC lyrics (`.lrc`). No GPU, no clock: text in, sorted phrases out.

/// One phrase to display from `start` (included) to `end` (excluded), in seconds.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// Format of a subtitle file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Srt,
    Lrc,
}

impl Format {
    /// From the extension of `path`; any other extension is guessed from the content.
    pub(crate) fn detect(path: &str, content: &str) -> Format {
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
pub(crate) fn parse(content: &str, format: Format, max_duration: f64) -> Result<Vec<Cue>, String> {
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
pub(crate) fn parse_timestamp(text: &str) -> Option<f64> {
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
pub(crate) fn parse_srt(content: &str) -> Result<Vec<Cue>, String> {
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
pub(crate) fn parse_lrc(content: &str, max_duration: f64) -> Vec<Cue> {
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
        let srt = "\u{feff}1\r\n00:00:01,000 --> 00:00:03,500\r\nL’été déjà là,\r\nc’est l’« œuvre » !\r\n\r\n2\r\n00:00:04,000 --> 00:00:05,250\r\nSecond\r\n";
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
}
