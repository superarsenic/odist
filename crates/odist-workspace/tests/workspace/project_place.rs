use odist_core::Id;
use odist_workspace::ProjectPlace;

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
        "odist:".to_owned(),
        "https://example.org".to_owned(),
        id.to_string(),
        format!("odist:{id}#"),
        format!("odist:{id}#x"),
        format!("odist:{id}#{id}#{id}"),
        format!("odist: {id}"),
        format!("ODIST:{id}"),
    ] {
        assert_eq!(ProjectPlace::of_link(&address), None, "{address}");
    }
}
