use symposium::domain::Issue;

#[test]
fn crate_exposes_domain_module() {
    let issue = Issue::builder("issue-1", "MT-649", "Build it", "Todo").build();
    assert_eq!(issue.identifier, "MT-649");
}
