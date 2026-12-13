use model_index_torrent::{parse_magnet, parse_metainfo};

#[test]
fn bep52_creator_reference_vectors() {
    for (fixture, v1, v2) in [
        (
            include_bytes!("fixtures/example-hybrid.torrent").as_slice(),
            Some("cec119d71a9a2d2dccaba9cdaf799e2e4e1b9c18"),
            "4d8a081ee60b6acacbeddc6d9ba182d190a669a446e6f854e40d6940e82b0037",
        ),
        (
            include_bytes!("fixtures/example-v2.torrent").as_slice(),
            None,
            "6fa85a665a77f3fdc022d9ba5ced43aefe2e0e7e7d2c31df63cd6c37aefc621a",
        ),
    ] {
        let meta = parse_metainfo(fixture).unwrap();
        assert_eq!(meta.hashes.v1.as_deref(), v1);
        assert_eq!(meta.hashes.v2.as_deref(), Some(v2));
        assert_eq!(meta.total_bytes, 82_189);
        assert_eq!(
            meta.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(),
            vec!["config.json", "nested/empty.txt", "nested/synthetic.bin"]
        );
        assert_eq!(parse_magnet(&meta.hashes.magnet_uri()).unwrap(), meta.hashes);
        assert_eq!(parse_metainfo(&meta.sanitized_bytes).unwrap(), meta);
    }
}
