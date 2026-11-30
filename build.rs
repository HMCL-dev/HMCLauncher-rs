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

/// Embed the Windows resources with the Cargo package version.
fn main() {
    // Cargo represents the optional fourth numeric component as build metadata.
    let package_version = env!("CARGO_PKG_VERSION");
    let (version, revision) = package_version
        .split_once('+')
        .unwrap_or((package_version, "0"));
    let parts: Vec<_> = version.split('.').collect();
    let [major, minor, patch] = parts[..] else {
        panic!("Expected package version in major.minor.patch format");
    };
    let [major, minor, patch, revision] = [major, minor, patch, revision].map(|part| {
        part.parse::<u16>()
            .expect("Expected a 16-bit numeric version component")
    });
    let display_version = package_version.replace('+', ".");
    let target = std::env::var("TARGET").expect("TARGET is not set by Cargo");

    println!("cargo:rustc-check-cfg=cfg(hmcl_winxp)");
    let winxp = cfg!(feature = "winxp") && target == "i686-win7-windows-msvc";
    if winxp {
        println!("cargo:rustc-cfg=hmcl_winxp");
        // XP lacks the modern dialog exports; resolve them only when the UI selects that path.
        println!("cargo:rustc-link-arg=/DELAYLOAD:comctl32.dll");
        println!("cargo:rustc-link-arg=delayimp.lib");
        println!("cargo:rerun-if-env-changed=VC_LTL");
        println!("cargo:rerun-if-env-changed=YY_THUNKS");
        println!("cargo:rerun-if-env-changed=VC_LTL_URL");
        println!("cargo:rerun-if-env-changed=YY_THUNKS_URL");
        #[cfg(feature = "winxp")]
        thunk::thunk();
    }

    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=resources/HMCL.ico");
    println!("cargo:rerun-if-changed=resources/HMCL.manifest");
    println!("cargo:rerun-if-changed={RESOURCE_FILE}");
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=RC_{target}");
    println!("cargo:rerun-if-env-changed=RC_{}", target.replace('-', "_"));
    println!("cargo:rustc-env=HMCL_LAUNCHER_VERSION={display_version}");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out_dir =
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR is not set by Cargo"));
    std::fs::write(out_dir.join("hmcl_version.h"), format!(
        "#define PROJECT_VERSION_STRING \"{display_version}\"\n#define PROJECT_VERSION_NUMERIC {major},{minor},{patch},{revision}\n#define HMCL_WINXP {}\n",
        u8::from(winxp)
    )).expect("Failed to write hmcl_version.h");
    if cfg!(all(windows, target_env = "msvc")) && target == "i686-win7-windows-gnu" {
        compile_mingw_resources(&target, &out_dir);
    } else {
        embed_resource::compile(RESOURCE_FILE, embed_resource::ParamsIncludeDirs([&out_dir]))
            .manifest_required()
            .unwrap();
    }
}

/// Produce the i686 COFF object MinGW needs when embed-resource would use MSVC's rc.exe.
fn compile_mingw_resources(target: &str, out_dir: &std::path::Path) {
    let windres = std::env::var_os(format!("RC_{target}"))
        .or_else(|| std::env::var_os(format!("RC_{}", target.replace('-', "_"))))
        .or_else(|| std::env::var_os("RC"))
        .unwrap_or_else(|| "windres".into());
    let object = out_dir.join("HMCL.o");
    let status = std::process::Command::new(&windres)
        .args(["-I", "resources", "-F", "pe-i386", "-O", "coff"])
        .arg("-I")
        .arg(out_dir)
        .arg(RESOURCE_FILE)
        .arg(&object)
        .status()
        .unwrap_or_else(|err| panic!("Failed to run {windres:?}: {err}"));
    assert!(status.success(), "{windres:?} exited with {status}");
    println!("cargo:rustc-link-arg-bins={}", object.display());
}
