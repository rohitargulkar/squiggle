fn main() {
    println!("cargo:rerun-if-changed=assets/squiggle.ico");
    embed_resource::compile("squiggle.rc", embed_resource::NONE).manifest_optional().unwrap();
}
