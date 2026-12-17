use std::path::{Path, PathBuf};

fn main() {
    let definitions = Path::new("../../third_party/lsh/definitions");
    let mut generator = lsh::compiler::Generator::new();
    generator
        .read_directory(definitions)
        .expect("read LSH definitions");
    let generated = generator.generate_rust().expect("compile LSH definitions");
    std::fs::write(
        PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("lsh_definitions.rs"),
        generated,
    )
    .expect("write LSH definitions");
    println!("cargo:rerun-if-changed={}", definitions.display());
}
