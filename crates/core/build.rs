//! Tells the tests whether the user's ROMs are available, so that the ones that need them
//! are reported as ignored, with a reason, instead of silently passing.

use std::{env, path::PathBuf};

/// For each game, the variable that says where its ROM is, its usual name, and what the tests check.
const ROMS: [(&str, &str, &str); 3] = [
    ("PORT_SOR_ROM_1", "sor1.zip", "has_sor1"),
    ("PORT_SOR_ROM_2", "sor2.zip", "has_sor2"),
    ("PORT_SOR_ROM_3", "sor3.zip", "has_sor3"),
];

fn main() {
    let roms = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../roms");
    println!("cargo::rerun-if-changed=build.rs");
    for (variable, name, flag) in ROMS {
        let path = env::var_os(variable).map_or_else(|| roms.join(name), PathBuf::from);
        println!("cargo::rustc-check-cfg=cfg({flag})");
        println!("cargo::rerun-if-env-changed={variable}");
        println!("cargo::rerun-if-changed={}", path.display());
        println!("cargo::rustc-env={variable}_PATH={}", path.display());
        if path.is_file() {
            println!("cargo::rustc-cfg={flag}");
        }
    }
}
