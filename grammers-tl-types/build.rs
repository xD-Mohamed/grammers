// Copyright 2020 - developers of the `grammers` project.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// https://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or https://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter};
use std::path::Path;

use grammers_tl_gen::{Config, Outputs, generate_rust_code};
use grammers_tl_parser::parse_tl_file;
use grammers_tl_parser::tl::Definition;

/// These built-ins have hand-written Rust implementations and use the TL
/// metagrammar rather than constructor syntax. Every other declaration must
/// parse, or the advertised layer would promise types missing from the build.
fn load_tl(file: &str) -> io::Result<Vec<Definition>> {
    let mut contents = String::new();
    for line in BufReader::new(File::open(file)?).lines() {
        let line = line?;
        let declaration = line
            .split_once("//")
            .map_or(line.as_str(), |(tl, _)| tl)
            .trim();
        if matches!(
            declaration,
            "int ? = Int;"
                | "long ? = Long;"
                | "double ? = Double;"
                | "string ? = String;"
                | "vector {t:Type} # [ t ] = Vector t;"
                | "vector#1cb5c415 {t:Type} # [ t ] = Vector t;"
                | "int128 4*[ int ] = Int128;"
                | "int256 8*[ int ] = Int256;"
        ) {
            continue;
        }
        contents.push_str(declaration);
        contents.push('\n');
    }
    parse_tl_file(&contents)
        .map(|d| {
            d.map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{file}: {e:?}")))
        })
        .collect()
}

/// Find the `// LAYER #` comment, and return its value if it's valid.
fn find_layer(file: &str) -> io::Result<Option<i32>> {
    const LAYER_MARK: &str = "LAYER";

    Ok(BufReader::new(File::open(file)?).lines().find_map(|line| {
        let line = line.unwrap();
        let trimmed = line.trim();
        trimmed
            .strip_prefix("//")
            .and_then(|s| s.split_once(LAYER_MARK))
            .and_then(|(_, s)| s.trim().parse().ok())
    }))
}

fn main() -> std::io::Result<()> {
    let layer = match find_layer("tl/api.tl")? {
        Some(x) => x,
        None => panic!("no layer information found in api.tl"),
    };

    let definitions = {
        let mut definitions = Vec::new();
        if cfg!(feature = "tl-api") {
            definitions.extend(load_tl("tl/api.tl")?);
        }
        if cfg!(feature = "tl-mtproto") {
            definitions.extend(load_tl("tl/mtproto.tl")?);
        }
        definitions
    };

    let output_dir = Path::new(&env::var("OUT_DIR").unwrap()).to_path_buf();
    let mut outputs = Outputs {
        common: BufWriter::new(File::create(output_dir.join("generated_common.rs"))?),
        types: BufWriter::new(File::create(output_dir.join("generated_types.rs"))?),
        functions: BufWriter::new(File::create(output_dir.join("generated_functions.rs"))?),
        enums: BufWriter::new(File::create(output_dir.join("generated_enums.rs"))?),
    };

    let config = Config {
        gen_name_for_id: true,
        deserializable_functions: cfg!(feature = "deserializable-functions"),
        impl_debug: cfg!(feature = "impl-debug"),
        impl_from_enum: cfg!(feature = "impl-from-enum"),
        impl_from_type: cfg!(feature = "impl-from-type"),
        impl_serde: cfg!(feature = "impl-serde"),
    };

    generate_rust_code(&mut outputs, &definitions, layer, &config)?;

    outputs.flush()?;

    Ok(())
}
