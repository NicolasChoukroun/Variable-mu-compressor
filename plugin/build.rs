//! Icons and version strings in the Windows binaries.
//!
//! A failure here is a *warning*, never a build error: a machine without the
//! Windows SDK's `rc.exe` should still be able to compile the plugin and run the
//! tests. A missing icon is cosmetic; a build that will not start is not.

#[cfg(windows)]
fn main() {
    let mut res = winres::WindowsResource::new();
    res.set("ProductName", "Variable MU Compressor");
    res.set("FileDescription", "Variable MU Compressor");
    // A commercial licence, closed source: the copyright line rather than a licence
    // name, because the terms live on the product's site and there is no source
    // distribution to accompany the binary.
    res.set(
        "LegalCopyright",
        "Copyright (C) 2026 Nicolas Choukroun. All rights reserved.",
    );
    if let Err(e) = res.compile() {
        println!("cargo:warning=could not compile the Windows resources: {e}");
    }
}

#[cfg(not(windows))]
fn main() {}
