use scribe_core::Id;
use scribe_workspace::ProjectPlace;

#[test]
fn links_name_a_document_and_perhaps_a_paragraph() {
    let document = Id::generate();
    for paragraph in [None, Some(Id::generate())] {
        let place = ProjectPlace {
            document,
            paragraph,
        };
        assert_eq!(ProjectPlace::of_link(&place.to_string()), Some(place));
    }
}

#[test]
fn other_addresses_are_no_places() {
    let id = Id::generate();
    for address in [
        String::new(),
        "scribe:".to_owned(),
        "https://example.org".to_owned(),
        id.to_string(),
        format!("scribe:{id}#"),
        format!("scribe:{id}#x"),
        format!("scribe:{id}#{id}#{id}"),
        format!("scribe: {id}"),
        format!("SCRIBE:{id}"),
    ] {
        assert_eq!(ProjectPlace::of_link(&address), None, "{address}");
    }
}
