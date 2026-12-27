use sanat_core::Id;
use sanat_workspace::ProjectPlace;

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
        "sanat:".to_owned(),
        "https://example.org".to_owned(),
        id.to_string(),
        format!("sanat:{id}#"),
        format!("sanat:{id}#x"),
        format!("sanat:{id}#{id}#{id}"),
        format!("sanat: {id}"),
        format!("SANAT:{id}"),
    ] {
        assert_eq!(ProjectPlace::of_link(&address), None, "{address}");
    }
}
