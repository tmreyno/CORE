//! This fixture also runs through the frontend's browser project loader.
use ffx_check_lib::project::{load_project, save_project};

#[test]
fn review_v2_retains_identity_searches_and_viewer_state() {
    let original = include_bytes!("../../tests/fixtures/projects/review-v2.cffx");
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("review.cffx");
    let output = dir.path().join("copy.cffx");
    std::fs::write(&input, original).unwrap();
    let before = load_project(input.to_str().unwrap()).project.unwrap();
    let saved = save_project(&before, output.to_str());
    assert!(saved.success, "{:?}", saved.error);
    let after = load_project(output.to_str().unwrap()).project.unwrap();

    for project in [&before, &after] {
        assert_eq!(project.project_id, "fixture-review-02");
        assert_eq!(project.case_number.as_deref(), Some("TEST-002"));
        assert_eq!(project.db_path.as_deref(), Some("review.ffxdb"));
        assert_eq!(project.tabs[0].id, "tab-image");
        assert_eq!(project.tabs[0].viewer_state["viewerOffset"], 512);
        assert_eq!(project.tabs[0].viewer_state["viewerSelection"][1], 574);
        assert_eq!(project.saved_searches[0].query, "\"sample text\"");
        assert!(project.saved_searches[0].case_sensitive);
    }
    assert_eq!(before.tabs[0].file_path, after.tabs[0].file_path);
    assert_eq!(std::fs::read(input).unwrap(), original);
}
