//! Встраивает иконку в exe как ресурс Windows: без неё проводник, панель задач
//! и Alt+Tab показывают стандартную пустую иконку.
//!
//! `rc.exe` из Windows SDK не обязателен — используем `windres` (MinGW, есть
//! в WinLibs), он даёт COFF-объект, который принимает и MSVC-линкер.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon-book-1.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let icon = std::fs::canonicalize("assets/icon-book-1.ico")
        .expect("app/assets/icon-book-1.ico должен существовать");
    let rc = out.join("app.rc");
    let res = out.join("app-res.o");

    let icon_path = icon.display().to_string().replace('\\', "\\\\");
    std::fs::write(&rc, format!("1 ICON \"{icon_path}\"\n")).unwrap();

    let status = Command::new("windres")
        .args(["-O", "coff", "-o"])
        .arg(&res)
        .arg(&rc)
        .status();

    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg={}", res.display());
        }
        Ok(s) => panic!("windres завершился с ошибкой: {s}"),
        Err(e) => panic!(
            "windres не найден ({e}). Нужен MinGW windres или rc.exe из Windows SDK \
             для встраивания иконки в exe."
        ),
    }
}
