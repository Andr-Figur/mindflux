use chrono::Local;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn now_iso() -> String {
    Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

pub fn today_ymd() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

pub fn file_mtime_ms(path: &Path) -> Option<u64> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    let dur = modified.duration_since(UNIX_EPOCH).ok()?;
    Some(dur.as_millis() as u64)
}

fn is_windows_reserved_stem(s: &str) -> bool {
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

pub fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_dash = false;

    for ch in input.trim().chars() {
        let mapped = match ch {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' => Some('a'),
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => Some('e'),
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => Some('i'),
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => Some('o'),
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => Some('u'),
            'ç' | 'Ç' => Some('c'),
            'ñ' | 'Ñ' => Some('n'),
            'ý' | 'ÿ' | 'Ý' => Some('y'),
            c if c.is_ascii_alphanumeric() => Some(c.to_ascii_lowercase()),
            _ => None,
        };

        if let Some(c) = mapped {
            out.push(c);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }

    let trimmed = out
        .trim_matches('-')
        .chars()
        .take(100)
        .collect::<String>()
        .trim_end_matches('-')
        .to_string();

    if trimmed.is_empty() {
        "mapa".into()
    } else if is_windows_reserved_stem(&trimmed) {
        format!("mapa-{}", trimmed)
    } else {
        trimmed
    }
}

pub fn safe_segment(seg: &str) -> Result<String, String> {
    let s = seg.trim();
    let has_forbidden = s.chars().any(|c| {
        matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 0x20
    });
    if s.is_empty()
        || s == "."
        || s == ".."
        || s.ends_with('.')
        || s.ends_with(' ')
        || has_forbidden
        || is_windows_reserved_stem(s)
    {
        return Err(format!("Identificador de arquivo inválido: '{}'", seg));
    }
    Ok(s.to_string())
}

/// Validates a relative node image path (must be `imagens/<safe_filename>`).
/// Rejects absolute paths, drive prefixes, `..` traversal, and nested subdirectories.
pub fn safe_image_rel_path(rel: &str) -> Result<std::path::PathBuf, String> {
    let normalized = rel.trim().replace('\\', "/");
    let path = Path::new(&normalized);
    if path.is_absolute() {
        return Err(format!("Caminho de imagem absoluto bloqueado: '{}'", rel));
    }
    let mut comps = path.components();
    let first = comps.next();
    let second = comps.next();
    if comps.next().is_some() {
        return Err(format!("Caminho de imagem inválido (subdiretórios não permitidos): '{}'", rel));
    }
    match (first, second) {
        (Some(std::path::Component::Normal(dir)), Some(std::path::Component::Normal(file)))
            if dir == "imagens" =>
        {
            let file_str = file
                .to_str()
                .ok_or_else(|| "Nome de imagem inválido (UTF-8)".to_string())?;
            let safe_file = safe_segment(file_str)?;
            Ok(std::path::PathBuf::from("imagens").join(safe_file))
        }
        _ => Err(format!(
            "Caminho de imagem fora de imagens/ bloqueado: '{}'",
            rel
        )),
    }
}

pub fn validate_export_extension(path: &Path) -> Result<String, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "json" | "md" | "ics" => Ok(ext),
        _ => Err(format!(
            "Extensão '.{}' não permitida para exportação. Permitidas: .json, .md, .ics",
            ext
        )),
    }
}

struct TempFileGuard {
    path: PathBuf,
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.path.exists() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(target_os = "windows")]
fn replace_file_windows(target: &Path, replacement: &Path, backup: &Path) -> std::io::Result<()> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn ReplaceFileW(
            lp_replaced_file_name: *const u16,
            lp_replacement_file_name: *const u16,
            lp_backup_file_name: *const u16,
            dw_replace_flags: u32,
            lp_exclude: *mut c_void,
            lp_reserved: *mut c_void,
        ) -> i32;
    }

    const REPLACEFILE_IGNORE_MERGE_ERRORS: u32 = 0x0000_0002;
    const REPLACEFILE_IGNORE_ACL_ERRORS: u32 = 0x0000_0004;

    let to_wide = |p: &Path| -> Vec<u16> {
        p.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };

    let w_target = to_wide(target);
    let w_repl = to_wide(replacement);
    let w_bak = to_wide(backup);

    let ok = unsafe {
        ReplaceFileW(
            w_target.as_ptr(),
            w_repl.as_ptr(),
            w_bak.as_ptr(),
            REPLACEFILE_IGNORE_MERGE_ERRORS | REPLACEFILE_IGNORE_ACL_ERRORS,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Removes leftover `.tmp` files in a directory (and optionally its subdirectories).
pub fn cleanup_stale_tmp_files(dir: &Path, recursive: bool) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if recursive {
                cleanup_stale_tmp_files(&p, true);
            }
            continue;
        }
        if p.extension().and_then(|e| e.to_str()) == Some("tmp") {
            let _ = fs::remove_file(&p);
        }
    }
}

/// Writes bytes safely without ever deleting the destination before replacement succeeds.
/// - Writes and flushes to a unique `.tmp` file in the same directory.
/// - On Windows: uses `ReplaceFileW` with a `.bak` backup file (deleted only after success),
///   falling back to a `.bak`-preserving swap that restores `.bak` if replacement fails.
/// - On Unix: uses atomic POSIX `rename`.
/// - Always cleans up any leftover `.tmp` file via `TempFileGuard`.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar diretório '{}': {}", parent.display(), e))?;
    }

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let tmp_path = path.with_file_name(format!(".{}.{}.{}.tmp", file_name, pid, stamp));
    let bak_path = path.with_file_name(format!(".{}.{}.{}.bak", file_name, pid, stamp));
    let _tmp_guard = TempFileGuard {
        path: tmp_path.clone(),
    };

    {
        let mut f = fs::File::create(&tmp_path)
            .map_err(|e| format!("Falha ao criar temporário '{}': {}", tmp_path.display(), e))?;
        f.write_all(bytes)
            .map_err(|e| format!("Falha ao gravar temporário '{}': {}", tmp_path.display(), e))?;
        let _ = f.sync_all();
    }

    let delays = [40u64, 90, 160, 280, 450];
    let mut last_err: Option<std::io::Error> = None;

    for (attempt, delay) in delays.iter().enumerate() {
        let res = if !path.exists() {
            fs::rename(&tmp_path, path)
        } else {
            #[cfg(target_os = "windows")]
            {
                match replace_file_windows(path, &tmp_path, &bak_path) {
                    Ok(()) => {
                        let _ = fs::remove_file(&bak_path);
                        Ok(())
                    }
                    Err(win_err) => {
                        // Safe .bak fallback for virtual filesystems (e.g. DriveFS):
                        // never delete `path`; move it to `.bak` and restore if rename fails.
                        if bak_path.exists() {
                            let _ = fs::remove_file(&bak_path);
                        }
                        match fs::rename(path, &bak_path) {
                            Ok(()) => match fs::rename(&tmp_path, path) {
                                Ok(()) => {
                                    let _ = fs::remove_file(&bak_path);
                                    Ok(())
                                }
                                Err(rename_err) => {
                                    let _ = fs::rename(&bak_path, path);
                                    Err(rename_err)
                                }
                            },
                            Err(_) => Err(win_err),
                        }
                    }
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = &bak_path;
                fs::rename(&tmp_path, path)
            }
        };

        match res {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt + 1 < delays.len() {
                    thread::sleep(Duration::from_millis(*delay));
                }
            }
        }
    }

    Err(format!(
        "Falha ao salvar '{}' de forma segura após tentativas: {}",
        path.display(),
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "erro desconhecido".into())
    ))
}

/// Writes UTF-8 text normalizing all line endings to portable LF (`\n`).
pub fn atomic_write_str(path: &Path, content: &str) -> Result<(), String> {
    let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
    atomic_write_bytes(path, normalized.as_bytes())
}

/// Writes UTF-8 text verbatim (used for RFC 5545 `.ics` files requiring CRLF).
pub fn atomic_write_raw_str(path: &Path, content: &str) -> Result<(), String> {
    atomic_write_bytes(path, content.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugifies_portuguese_and_spanish() {
        assert_eq!(slugify("Sistema em Rust"), "sistema-em-rust");
        assert_eq!(slugify("Finanças & Ação 2026!"), "financas-acao-2026");
        assert_eq!(slugify("  Diseño / Español  "), "diseno-espanol");
        assert_eq!(slugify("???"), "mapa");
        assert_eq!(slugify("CON"), "mapa-con");
        assert_eq!(slugify("nul"), "mapa-nul");
    }

    #[test]
    fn rejects_unsafe_segments() {
        assert!(safe_segment("..").is_err());
        assert!(safe_segment("foo/bar").is_err());
        assert!(safe_segment("a\\b").is_err());
        assert!(safe_segment("a*b?c<d>").is_err());
        assert!(safe_segment("CON").is_err());
        assert!(safe_segment("aux.md").is_err());
        assert!(safe_segment("n1").is_ok());
    }

    #[test]
    fn validates_image_rel_paths_and_export_extensions() {
        assert!(safe_image_rel_path("imagens/n1.png").is_ok());
        assert!(safe_image_rel_path("imagens/../../secret.png").is_err());
        assert!(safe_image_rel_path("../secret.png").is_err());
        assert!(safe_image_rel_path("C:\\Windows\\system.ini").is_err());
        assert!(safe_image_rel_path("/etc/passwd").is_err());
        assert!(safe_image_rel_path("outra/n1.png").is_err());

        assert!(validate_export_extension(Path::new("mapa.json")).is_ok());
        assert!(validate_export_extension(Path::new("mapa.MD")).is_ok());
        assert!(validate_export_extension(Path::new("agenda.ics")).is_ok());
        assert!(validate_export_extension(Path::new("script.bat")).is_err());
        assert!(validate_export_extension(Path::new("virus.exe")).is_err());
    }

    #[test]
    fn safe_atomic_replace_leaves_no_tmp_or_bak_and_cleans_stale_tmp() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mapa.json");
        atomic_write_str(&file, "{\"v\":1}").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"v\":1}");

        // Overwrite existing file using ReplaceFileW / atomic rename
        atomic_write_str(&file, "{\"v\":2}").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"v\":2}");

        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(leftovers, vec!["mapa.json"]);

        // Stale .tmp cleanup
        let stale = dir.path().join(".mapa.json.old.tmp");
        fs::write(&stale, "partial").unwrap();
        assert!(stale.exists());
        cleanup_stale_tmp_files(dir.path(), true);
        assert!(!stale.exists());
    }
}
