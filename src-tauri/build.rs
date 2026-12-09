fn main() {
    assert_eq!(
        std::env::var("CARGO_CFG_TARGET_OS").as_deref(),
        Ok("windows"),
        "Crypto Coin Tool is built for Windows targets"
    );
    tauri_build::build();
}
