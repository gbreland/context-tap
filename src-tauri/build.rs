fn main() {
    println!("cargo:rerun-if-env-changed=CONTEXT_TAP_BUILD");
    println!("cargo:rustc-env=CONTEXT_TAP_BUILD={}", build_number());
    tauri_build::build();
}

fn build_number() -> String {
    if let Ok(text) = std::env::var("CONTEXT_TAP_BUILD") {
        let text = text.trim();
        if !text.is_empty() && text.chars().all(|c| c.is_ascii_digit()) {
            return text.to_string();
        }
    }
    "0".into()
}
