//! A native library of another version is refused, and nothing is published.
//! @spec FR-35 (ABI01), NFR-2

mod support;

use support::{DEV, Folder, Installation, expect_caught, expect_json, expect_text, run_as};

#[test]
fn another_abi_version_is_refused() {
    expect_caught("abi-version:7", "M6001", 3, &["ABI", "7", "1"]);
}

#[test]
fn another_llvm_version_is_refused() {
    let installation = Installation::new();
    let stand_in = support::lib().join("stand-ins/other_llvm.so");
    installation.replace("libmedusa_backend_testing.so", &stand_in);

    let folder = Folder::new();
    let named = ["LLVM", "22.1", "23.1"];
    let arguments = ["build", "--thin", "1"];
    let output = run_as(&installation.medusa(), &folder, &arguments, None);
    expect_text(&output, "M6001", 3, &named);
    let arguments = ["run", "--thin", "1", "--json"];
    let output = run_as(&installation.medusa(), &folder, &arguments, None);
    expect_json(&output, "M6001", 3, &named);
    assert_eq!(folder.names(DEV), [""; 0]);
}
