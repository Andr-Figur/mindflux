use chrono::Local;
use std::fs;
use std::path::Path;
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

    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "mapa".into()
    } else {
        trimmed
    }
}

pub fn safe_segment(seg: &str) -> Result<String, String> {
    let s = seg.trim();
    if s.is_empty()
        || s == "."
        || s == ".."
        || s.contains('/')
        || s.contains('\\')
        || s.contains(':')
        || s.contains('\0')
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

/// Writes bytes safely with retry logic tailored for Google DriveFS on Windows.
/// Uses write-to-temp + atomic rename when possible, with short backoff retries
/// in case DriveFS momentarily locks the destination file while syncing.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar diretório '{}': {}", parent.display(), e))?;
    }

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let tmp_path = path.with_file_name(format!(".{}.{}.tmp", file_name, stamp));

    fs::write(&tmp_path, bytes)
        .map_err(|e| format!("Falha ao gravar temporário '{}': {}", tmp_path.display(), e))?;

    let delays = [40u64, 90, 160, 280, 450];
    let mut last_err = None;

    for (attempt, delay) in delays.iter().enumerate() {
        // On Windows, fs::rename fails if target exists; remove-then-rename or fallback direct write.
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        match fs::rename(&tmp_path, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt + 1 < delays.len() {
                    thread::sleep(Duration::from_millis(*delay));
                }
            }
        }
    }

    // Fallback: direct overwrite with retry (DriveFS sometimes dislikes cross-handle rename)
    let _ = fs::remove_file(&tmp_path);
    for delay in delays {
        match fs::write(path, bytes) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                thread::sleep(Duration::from_millis(delay));
            }
        }
    }

    Err(format!(
        "Falha ao salvar '{}' após tentativas: {}",
        path.display(),
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "erro desconhecido".into())
    ))
}

pub fn atomic_write_str(path: &Path, content: &str) -> Result<(), String> {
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
    }

    #[test]
    fn rejects_unsafe_segments() {
        assert!(safe_segment("..").is_err());
        assert!(safe_segment("foo/bar").is_err());
        assert!(safe_segment("a\\b").is_err());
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
}
