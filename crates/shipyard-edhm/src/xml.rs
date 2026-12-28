use crate::input::number;
use quick_xml::{Reader, events::Event};

const BAD: &str = "Check the three colour rows in GUIColour / Default.";

fn triple(text: &str) -> Result<[f64; 3], String> {
    if text.len() > 1024 {
        return Err(BAD.into());
    }
    let parts: Vec<_> = text.split(',').map(str::trim).collect();
    if let [r, g, b] = parts.as_slice() {
        return Ok([number(r)?, number(g)?, number(b)?]);
    }
    // Decimal commas may alternate with separators. Whitespace disambiguates mixed integers.
    let spaced: Vec<_> = text
        .split_whitespace()
        .map(|s| s.trim_end_matches(','))
        .collect();
    if let [r, g, b] = spaced.as_slice() {
        return Ok([number(r)?, number(g)?, number(b)?]);
    }
    if parts.len() == 6 {
        let at = |i: usize| number(&format!("{}.{}", parts[i], parts[i + 1]));
        return Ok([at(0)?, at(2)?, at(4)?]);
    }
    Err(BAD.into())
}

pub(super) fn parse(s: &str) -> Result<Option<[[f64; 3]; 3]>, String> {
    let mut reader = Reader::from_str(s.trim_start_matches('\u{feff}'));
    let mut path = Vec::new();
    let mut text = String::new();
    let mut rows = [None; 3];
    loop {
        match reader.read_event().map_err(|_| BAD)? {
            Event::Start(e) => {
                if path.len() >= 64 {
                    return Err(BAD.into());
                }
                path.push(e.local_name().as_ref().to_ascii_lowercase());
                text.clear();
            }
            Event::Text(e) => text.push_str(e.as_ref()),
            Event::CData(e) => text.push_str(e.as_ref()),
            Event::End(_) => {
                let tag = path.pop().ok_or(BAD)?;
                if let [.., gui, default] = path.as_slice()
                    && gui == "guicolour"
                    && default == "default"
                    && let Some(i) = ["matrixred", "matrixgreen", "matrixblue"]
                        .iter()
                        .position(|k| *k == tag)
                    && rows[i].replace(triple(&text)?).is_some()
                {
                    return Err(BAD.into());
                }
                text.clear();
            }
            Event::DocType(_) => return Err(BAD.into()),
            Event::Eof => break,
            _ => {}
        }
    }
    if !path.is_empty() {
        return Err(BAD.into());
    }
    match rows {
        [Some(r), Some(g), Some(b)] => Ok(Some([r, g, b])),
        [None, None, None] => Ok(None),
        _ => Err(BAD.into()),
    }
}
