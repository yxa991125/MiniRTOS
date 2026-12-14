#[path = "../shared/build.rs"]
mod firmware;

fn main() {
    firmware::build(cortexos_types::firmware_identity::TRUSTED_APP);
}
