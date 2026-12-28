use flate2::read::GzDecoder;
use serde_json::Value;
use shipyard_hud::Look;
use std::io::{BufRead, BufReader};

fn look(text: &Value) -> Look {
    let v: Value = serde_json::from_str(text.as_str().unwrap()).unwrap();
    Look::from_params(&v["params"]).unwrap()
}

#[test]
fn dll_reference() {
    let path = std::env::var_os("SHIPYARD_REFERENCE")
        .unwrap_or_else(|| "tests/data/themes.jsonl.gz".into());
    let lines = BufReader::new(GzDecoder::new(std::fs::File::open(path).unwrap())).lines();
    let mut count = 0;
    for (i, line) in lines.enumerate() {
        let v: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let mut base = look(&v["base"]);
        let check = |actual: &Look, key: &str| {
            let got = format!("{{\n{}\n}}\n", actual.params_text());
            let want = v[key].as_str().unwrap();
            if got != want {
                let n = got
                    .bytes()
                    .zip(want.bytes())
                    .position(|(a, b)| a != b)
                    .unwrap_or(got.len().min(want.len()));
                let context =
                    |s: &str| s[n.saturating_sub(240)..(n + 180).min(s.len())].to_string();
                panic!(
                    "case {i} {key}\nexpected {}\nactual {}",
                    context(want),
                    context(&got)
                );
            }
        };
        check(&base, "base");
        assert_eq!(base.hash(), v["base_hash"], "case {i}");
        base.apply_theme(&look(&v["theme"]));
        check(&base, "look");
        assert_eq!(base.hash(), v["hash"], "case {i}");
        count += 1;
    }
    assert!(count >= 400);
}
