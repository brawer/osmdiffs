// SPDX-FileCopyrightText: 2026 Sascha Brawer <sascha@brawer.ch>
// SPDX-License-Identifier: MIT

//! Build tool to generate Rust wrappers for protocol buffers, and to
//! find the phone number metadata of the `phonenumber` crate.

use std::io::{Error, Result};
use std::path::PathBuf;
use std::process::Command;

fn main() -> Result<()> {
    prost_build::compile_protos(&["src/tables/feature.proto"], &["src/"])?;
    let metadata = phonenumber_metadata()?;
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.lock");
    println!("cargo:rerun-if-changed={}", metadata.display());
    println!(
        "cargo:rustc-env=PHONENUMBER_METADATA={}",
        metadata.display()
    );
    Ok(())
}

/// The path of `PhoneNumberMetadata.xml` in the source of the
/// `phonenumber` crate that we build with, from which
/// `src/utils/phone.rs` builds a metadata database for each thread
/// ([brawer/osmdiffs#1334](https://github.com/brawer/osmdiffs/issues/1334)).
/// The crate embeds the same file, but only in a database that all
/// threads share behind one lock.
fn phonenumber_metadata() -> Result<PathBuf> {
    let cargo = std::env::var("CARGO").map_err(Error::other)?;
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").map_err(Error::other)?;
    let target = std::env::var("TARGET").map_err(Error::other)?;
    let output = Command::new(cargo)
        .current_dir(&manifest_dir)
        .args(["metadata", "--format-version", "1", "--offline"])
        .args(["--filter-platform", &target])
        .output()?;
    if !output.status.success() {
        return Err(Error::other(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    let metadata: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(Error::other)?;
    let manifest = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["name"] == "phonenumber")
        .and_then(|p| p["manifest_path"].as_str())
        .ok_or_else(|| Error::other("cargo metadata lists no phonenumber crate"))?;
    let path = PathBuf::from(manifest)
        .parent()
        .ok_or_else(|| Error::other("phonenumber has no source directory"))?
        .join("assets/PhoneNumberMetadata.xml");
    if !path.is_file() {
        return Err(Error::other(format!("no such file: {}", path.display())));
    }
    Ok(path)
}
