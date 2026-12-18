//! Start with Windows: the `HKCU\...\Run` value locaDev writes (design §6.14).

use std::path::Path;

/// `"<exe>" --autostart`, the path in double quotes.
pub fn run_value(exe: &Path) -> String {
    format!("\"{}\" --autostart", exe.display())
}

/// The Run value starts **this** exe with `--autostart` (path compared
/// without regard to case, as Windows does).
pub fn is_ours(value: &str, exe: &Path) -> bool {
    value.to_lowercase() == run_value(exe).to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_is_quoted_exe_with_flag() {
        let exe = Path::new(r"C:\Users\bas\AppData\Local\locaDev\locadev.exe");
        assert_eq!(
            run_value(exe),
            r#""C:\Users\bas\AppData\Local\locaDev\locadev.exe" --autostart"#
        );
    }

    #[test]
    fn is_ours_ignores_case_and_rejects_other_exe() {
        let exe = Path::new(r"C:\Users\bas\AppData\Local\locaDev\locadev.exe");
        assert!(is_ours(
            r#""c:\users\BAS\appdata\local\locadev\LOCADEV.EXE" --autostart"#,
            exe
        ));
        assert!(!is_ours(
            r#""C:\Users\bas\AppData\Local\locaDev\locadev.previous.exe" --autostart"#,
            exe
        ));
        assert!(!is_ours(
            r#""C:\Users\bas\AppData\Local\locaDev\locadev.exe""#,
            exe
        ));
        assert!(!is_ours("", exe));
    }
}
