//! Import files dropped onto the viewer window.

use std::path::{Path, PathBuf};

use bibites_io::storage::{SaveBrowser, StoragePaths};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImportedFileKind {
    Save,
    Bibite,
    Template,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ImportedFile {
    pub kind: ImportedFileKind,
    pub path: PathBuf,
}

/// Validates and imports one supported file without replacing an existing file.
pub(crate) fn import_file(source: &Path, storage: &StoragePaths) -> Result<ImportedFile, String> {
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let name = source
        .file_stem()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "the dropped file has no valid name".to_owned())?;

    match extension.as_str() {
        "zip" => {
            bibites_io::load_world_contents(source, None)
                .map_err(|error| format!("{} is not a readable save: {error}", source.display()))?;
            let path = SaveBrowser::new(storage.clone())
                .save_as_file(source, name, false)
                .map_err(|error| error.to_string())?;
            Ok(ImportedFile {
                kind: ImportedFileKind::Save,
                path,
            })
        }
        "bb8" => {
            bibites_io::load_genome(source).map_err(|error| error.to_string())?;
            let file_name = bibites_io::storage::sanitize_file_name(name, "bb8")
                .map_err(|error| error.to_string())?;
            storage.ensure_layout().map_err(|error| error.to_string())?;
            let path = storage.bibites_dir().join(file_name);
            if path.exists() {
                return Err(format!("{} already exists", path.display()));
            }
            std::fs::copy(source, &path).map_err(|error| error.to_string())?;
            Ok(ImportedFile {
                kind: ImportedFileKind::Bibite,
                path,
            })
        }
        "bb8template" => {
            let (path, _) = SaveBrowser::new(storage.clone())
                .import_template(source, name, false)
                .map_err(|error| error.to_string())?;
            Ok(ImportedFile {
                kind: ImportedFileKind::Template,
                path,
            })
        }
        _ => Err("unsupported file type; drop a .zip, .bb8 or .bb8template file".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("rustibites-import-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temporary directory");
        dir
    }

    fn save(path: &Path) {
        let loaded = crate::app::LoadedWorld::load(None, 13, 1, 0).expect("starter world");
        let mut contents = loaded.world.to_contents();
        contents.scene.version = bibites_io::version::PRESENT.to_owned();
        bibites_io::save_world_contents(path, &contents).expect("write save");
    }

    fn genome(path: &Path) {
        bibites_io::save_genome(
            path,
            &bibites_core::genome::Genome::starter(),
            &bibites_core::genome::GenomeMeta::default(),
            &bibites_core::brain::Brain::starter(),
        )
        .expect("write genome");
    }

    fn template(path: &Path) {
        bibites_io::save_template(
            path,
            &bibites_core::genome::Genome::starter(),
            &bibites_core::genome::GenomeMeta::default(),
            &bibites_core::brain::Brain::starter(),
            &bibites_io::TemplateMeta::default(),
        )
        .expect("write template");
    }

    #[test]
    fn imports_valid_saves_genomes_and_templates_into_their_library_folders() {
        let root = temp_dir("valid");
        let incoming = root.join("incoming");
        std::fs::create_dir_all(&incoming).expect("incoming folder");
        let paths = StoragePaths::new(root.join("userdata"));
        let save_source = incoming.join("ocean.zip");
        let genome_source = incoming.join("visitor.bb8");
        let template_source = incoming.join("champion.bb8template");
        save(&save_source);
        genome(&genome_source);
        template(&template_source);

        let imported_save = import_file(&save_source, &paths).expect("import save");
        let imported_genome = import_file(&genome_source, &paths).expect("import genome");
        let imported_template = import_file(&template_source, &paths).expect("import template");

        assert_eq!(imported_save.kind, ImportedFileKind::Save);
        assert_eq!(imported_save.path, paths.saves_dir().join("ocean.zip"));
        assert_eq!(imported_genome.kind, ImportedFileKind::Bibite);
        assert_eq!(
            imported_genome.path,
            paths.bibites_dir().join("visitor.bb8")
        );
        assert_eq!(imported_template.kind, ImportedFileKind::Template);
        assert_eq!(
            imported_template.path,
            paths.templates_dir().join("champion.bb8template")
        );
        assert!(bibites_io::load_world_contents(&imported_save.path, None).is_ok());
        assert!(bibites_io::load_genome(&imported_genome.path).is_ok());
        assert!(bibites_io::load_template(&imported_template.path).is_ok());

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_invalid_or_duplicate_imports_without_replacing_existing_files() {
        let root = temp_dir("invalid");
        let incoming = root.join("incoming");
        std::fs::create_dir_all(&incoming).expect("incoming folder");
        let paths = StoragePaths::new(root.join("userdata"));
        paths.ensure_layout().expect("storage folders");
        let invalid = incoming.join("broken.zip");
        std::fs::write(&invalid, b"not a save").expect("invalid save");
        assert!(import_file(&invalid, &paths).is_err());
        assert!(!paths.saves_dir().join("broken.zip").exists());

        let source = incoming.join("same.zip");
        save(&source);
        let destination = paths.saves_dir().join("same.zip");
        std::fs::write(&destination, b"keep this file").expect("existing destination");
        assert!(import_file(&source, &paths).is_err());
        assert_eq!(
            std::fs::read(&destination).expect("read existing"),
            b"keep this file"
        );

        let unsupported = incoming.join("notes.txt");
        std::fs::write(&unsupported, b"text").expect("unsupported file");
        assert!(import_file(&unsupported, &paths).is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}
