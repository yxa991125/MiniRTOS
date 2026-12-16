#[path = "../shared/build.rs"]
mod firmware;

use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    firmware::build(cortexos_types::firmware_identity::PROTECTED_BENCH);
    if env::var_os("CARGO_FEATURE_HYBRID_M6").is_some()
        || env::var_os("CARGO_FEATURE_M6_LOCAL_ONLY").is_some()
    {
        generate_vectors();
    }
}

// The corpus has a fixed schema. Read only the two unescaped ASCII fields,
// never the expected classifications.
fn generate_vectors() {
    const PATH: &str = "../../experiments/hybrid-isolation/parser_vectors.json";
    println!("cargo:rerun-if-changed={PATH}");
    let json = fs::read_to_string(PATH).expect("read parser vectors");
    let mut source = String::from("pub const M6_VECTORS: &[(&str, &[u8])] = &[\n");
    let mut count = 0;
    let mut case = None;
    for line in json.split([',', '{', '}']) {
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "\"case_id\"" => {
                assert!(case.is_none());
                assert_eq!(value, format!("\"P{:03}\"", count + 1));
                case = Some(value);
            }
            "\"input_hex\"" => {
                let id = case.take().expect("case_id before input_hex");
                let hex = value
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .unwrap();
                assert!(hex.is_ascii() && hex.len() % 2 == 0 && hex.len() <= 384);
                let bytes: Vec<_> = (0..hex.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("input_hex"))
                    .collect();
                std::str::from_utf8(&bytes).expect("UTF-8 parser input");
                writeln!(source, "    ({id}, &{bytes:?}),").unwrap();
                count += 1;
            }
            _ => {}
        }
    }
    assert!(case.is_none());
    assert_eq!(count, 45);
    source.push_str("];\n");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(dir.join("m6_vectors.rs"), source).expect("write M6 vectors");
}
