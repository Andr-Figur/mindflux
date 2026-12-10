use crate::fs_utils::{
    atomic_write_bytes, atomic_write_str, cleanup_stale_tmp_files, file_mtime_ms,
};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone)]
pub struct StorageEntry {
    pub name: String,
    pub is_dir: bool,
    pub is_regular_file: bool,
}

/// Storage abstraction isolating all MindFlux file access.
/// Desktop uses `LocalFsStorage`; future mobile (Android/iOS) targets can swap in
/// a Google Drive API backend implementing this trait without changing workspace logic.
pub trait StorageBackend: Send + Sync {
    fn ensure_dir(&self, rel: &str) -> Result<(), String>;
    fn exists(&self, rel: &str) -> bool;
    fn is_dir(&self, rel: &str) -> bool;
    fn is_regular_file(&self, rel: &str) -> bool;
    fn read_text(&self, rel: &str) -> Result<String, String>;
    fn write_text(&self, rel: &str, content: &str) -> Result<(), String>;
    fn read_bytes(&self, rel: &str) -> Result<Vec<u8>, String>;
    fn write_bytes(&self, rel: &str, bytes: &[u8]) -> Result<(), String>;
    fn remove_file(&self, rel: &str) -> Result<(), String>;
    fn remove_dir_all(&self, rel: &str) -> Result<(), String>;
    fn list_entries(&self, rel: &str) -> Result<Vec<StorageEntry>, String>;
    fn mtime_ms(&self, rel: &str) -> Option<u64>;
    fn cleanup_stale_tmp(&self, rel: &str, recursive: bool);
}

#[derive(Debug, Clone)]
pub struct LocalFsStorage {
    root: PathBuf,
}

impl LocalFsStorage {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn resolve(&self, rel: &str) -> Result<PathBuf, String> {
        let trimmed = rel.trim().replace('\\', "/");
        if trimmed.is_empty() || trimmed == "." {
            return Ok(self.root.clone());
        }
        let p = Path::new(&trimmed);
        if p.is_absolute() {
            return Err(format!("Caminho relativo esperado, recebido absoluto: '{}'", rel));
        }
        let mut out = self.root.clone();
        for comp in p.components() {
            match comp {
                Component::Normal(seg) => out.push(seg),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(format!("Caminho inválido fora da raiz: '{}'", rel));
                }
            }
        }
        Ok(out)
    }
}

impl StorageBackend for LocalFsStorage {
    fn ensure_dir(&self, rel: &str) -> Result<(), String> {
        let full = self.resolve(rel)?;
        fs::create_dir_all(&full)
            .map_err(|e| format!("Falha ao criar diretório '{}': {}", full.display(), e))
    }

    fn exists(&self, rel: &str) -> bool {
        self.resolve(rel).map(|p| p.exists()).unwrap_or(false)
    }

    fn is_dir(&self, rel: &str) -> bool {
        self.resolve(rel).map(|p| p.is_dir()).unwrap_or(false)
    }

    fn is_regular_file(&self, rel: &str) -> bool {
        self.resolve(rel)
            .ok()
            .and_then(|p| fs::symlink_metadata(p).ok())
            .map(|m| m.is_file() && !m.file_type().is_symlink())
            .unwrap_or(false)
    }

    fn read_text(&self, rel: &str) -> Result<String, String> {
        let full = self.resolve(rel)?;
        fs::read_to_string(&full)
            .map_err(|e| format!("Não foi possível ler '{}': {}", full.display(), e))
    }

    fn write_text(&self, rel: &str, content: &str) -> Result<(), String> {
        let full = self.resolve(rel)?;
        atomic_write_str(&full, content)
    }

    fn read_bytes(&self, rel: &str) -> Result<Vec<u8>, String> {
        let full = self.resolve(rel)?;
        fs::read(&full).map_err(|e| format!("Não foi possível ler '{}': {}", full.display(), e))
    }

    fn write_bytes(&self, rel: &str, bytes: &[u8]) -> Result<(), String> {
        let full = self.resolve(rel)?;
        atomic_write_bytes(&full, bytes)
    }

    fn remove_file(&self, rel: &str) -> Result<(), String> {
        let full = self.resolve(rel)?;
        if full.exists() {
            fs::remove_file(&full)
                .map_err(|e| format!("Falha ao remover '{}': {}", full.display(), e))?;
        }
        Ok(())
    }

    fn remove_dir_all(&self, rel: &str) -> Result<(), String> {
        let full = self.resolve(rel)?;
        if full.exists() {
            fs::remove_dir_all(&full)
                .map_err(|e| format!("Falha ao apagar '{}': {}", full.display(), e))?;
        }
        Ok(())
    }

    fn list_entries(&self, rel: &str) -> Result<Vec<StorageEntry>, String> {
        let full = self.resolve(rel)?;
        if !full.exists() {
            return Ok(Vec::new());
        }
        let rd = fs::read_dir(&full)
            .map_err(|e| format!("Falha ao listar '{}': {}", full.display(), e))?;
        let mut out = Vec::new();
        for entry in rd.flatten() {
            let Some(name) = entry.file_name().to_str().map(String::from) else {
                continue;
            };
            let meta = fs::symlink_metadata(entry.path()).ok();
            let is_symlink = meta
                .as_ref()
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false);
            let is_dir = !is_symlink && meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let is_regular_file = !is_symlink && meta.as_ref().map(|m| m.is_file()).unwrap_or(false);
            out.push(StorageEntry {
                name,
                is_dir,
                is_regular_file,
            });
        }
        Ok(out)
    }

    fn mtime_ms(&self, rel: &str) -> Option<u64> {
        let full = self.resolve(rel).ok()?;
        file_mtime_ms(&full)
    }

    fn cleanup_stale_tmp(&self, rel: &str, recursive: bool) {
        if let Ok(full) = self.resolve(rel) {
            cleanup_stale_tmp_files(&full, recursive);
        }
    }
}
