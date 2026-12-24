use crate::documents::documents;
use crate::sample::chapter;
use proptest::prelude::*;
use scribe_interchange::{Assets, from_json, to_json};
use serde_json::{Value, json};

fn check(json: &[u8]) {
    if let Ok(import) = from_json(json) {
        assert_eq!(import.document.validate(), Ok(()));
        let again = to_json(&import.document, &import.assets);
        assert_eq!(
            from_json(again.as_bytes()).unwrap().document,
            import.document
        );
    }
}

fn replacements() -> impl Strategy<Value = Value> {
    prop::sample::select(vec![
        Value::Null,
        json!(true),
        json!(0),
        json!(-1),
        json!(1.5),
        json!(4294967296_u64),
        json!(1e300),
        json!(""),
        json!("table"),
        json!("\u{FFFC}"),
        json!([]),
        json!({}),
        json!({"kind": "bullet"}),
    ])
}

fn change(value: &mut Value, at: &mut usize, new: &Value) -> bool {
    if *at == 0 {
        *value = new.clone();
        return true;
    }
    *at -= 1;
    match value {
        Value::Array(values) => values.iter_mut().any(|value| change(value, at, new)),
        Value::Object(entries) => entries.values_mut().any(|value| change(value, at, new)),
        _ => false,
    }
}

#[test]
fn a_file_cut_short_is_refused() {
    let old = chapter(3);
    let new = to_json(&from_json(old.as_bytes()).unwrap().document, &Assets::new());
    for json in [old, new] {
        let whole = json.trim_end().len();
        for length in (0..whole).step_by(97).chain(whole - 20..whole) {
            assert!(from_json(&json.as_bytes()[..length]).is_err(), "{length}");
        }
    }
}

proptest! {
    #[test]
    fn changed_bytes_do_no_harm(
        number in 1_usize..=8,
        changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..4),
    ) {
        let mut json = chapter(number).into_bytes();
        for (at, byte) in changes {
            let at = at.index(json.len());
            json[at] = byte;
        }
        check(&json);
    }

    #[test]
    fn changed_values_do_no_harm(document in documents(), at in 0_usize..200, new in replacements()) {
        let mut json: Value = serde_json::from_str(&to_json(&document, &Assets::new())).unwrap();
        change(&mut json, &mut at.clone(), &new);
        check(json.to_string().as_bytes());
    }

    #[test]
    fn changed_values_in_old_files_do_no_harm(number in 1_usize..=8, at in 0_usize..2000, new in replacements()) {
        let mut json: Value = serde_json::from_str(&chapter(number)).unwrap();
        change(&mut json, &mut at.clone(), &new);
        check(json.to_string().as_bytes());
    }
}
