/*
 * Copyright (C) 2025 Glavo. All rights reserved.
 * DO NOT ALTER OR REMOVE COPYRIGHT NOTICES OR THIS FILE HEADER.
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

/// Point at the launcher's Windows resource script.
const RESOURCE_FILE: &str = "resources/HMCL.rc";

/// Generate version metadata for the Windows resource script and expose it to
/// the crate as build-time environment variables.
fn main() {
    let version = env!("CARGO_PKG_VERSION").replace('+', ".");
    let parts: Vec<_> = version.split('.').collect();
    let [major, minor, patch, tweak] = parts.as_slice() else {
        panic!("Expected package version in major.minor.patch+tweak format");
    };
    let macros = [
        format!("PROJECT_VERSION={version}"),
        format!("PROJECT_VERSION_MAJOR={major}"),
        format!("PROJECT_VERSION_MINOR={minor}"),
        format!("PROJECT_VERSION_PATCH={patch}"),
        format!("PROJECT_VERSION_TWEAK={tweak}"),
    ];
    let target = std::env::var("TARGET").expect("TARGET is not set by Cargo");

    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=resources/HMCL.ico");
    println!("cargo:rerun-if-changed={RESOURCE_FILE}");
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=RC_{target}");
    println!("cargo:rerun-if-env-changed=RC_{}", target.replace('-', "_"));
    println!("cargo:rustc-env=HMCL_LAUNCHER_VERSION={version}");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile(RESOURCE_FILE, &macros)
            .manifest_optional()
            .unwrap();
    }
}
