#[test]
fn standalone_review_contract() {
    run_contract("tests/gf_review.py");
}

#[test]
fn build_review_contract() {
    run_contract("tests/gf_build_review.py");
}

fn run_contract(script: &str) {
    let status = std::process::Command::new("python3")
        .args(["-I", script])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("GOODFLOWS", env!("CARGO_BIN_EXE_goodflows"))
        .status()
        .unwrap();
    assert!(status.success());
}
