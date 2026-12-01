//! Parses every .funscript in a folder of real scripts.
//! Set GALAXY_TEST_SCRIPTS to the folder (e.g. "../../test folder"); skipped when unset.

use galaxy_core::funscript::{axis_suffix, Script};

#[test]
fn parses_all_real_scripts() {
    let Ok(dir) = std::env::var("GALAXY_TEST_SCRIPTS") else {
        eprintln!("GALAXY_TEST_SCRIPTS not set, skipping");
        return;
    };
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).expect("test folder readable") {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let Some(axis) = axis_suffix(&name) else {
            continue;
        };
        let text = std::fs::read_to_string(&path).unwrap();
        let s = Script::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        // Positions stay in range everywhere, including between actions.
        let end = s.duration_ms() as f64;
        let mut t = 0.0;
        while t <= end {
            let p = s.position_at(t);
            assert!((0.0..=100.0).contains(&p), "{name}: {p} at {t}");
            t += 7.3;
        }
        eprintln!(
            "{axis:>7}  {:>6} actions  {:>8} ms  {name}",
            s.actions.len(),
            s.duration_ms()
        );
        count += 1;
    }
    assert!(count > 0, "no scripts found in {dir}");
}
