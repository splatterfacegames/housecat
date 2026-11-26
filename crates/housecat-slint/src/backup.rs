//! Backup, Restore & Byron Kit Relocate view (journey H-29, matching H-29.png).
//! Calls `project_backup`, `project_restore`, and `kit_relocate` through the
//! action registry, with native `rfd` Browse dialogs.

use serde_json::json;

use crate::App;

impl App {
    pub fn refresh_backup_view(&self) {
        let name = self
            .workspace
            .borrow()
            .current_project()
            .map(|p| p.name.clone())
            .unwrap_or_default();
        self.window.set_backup_project_name(name.into());
    }

    pub fn browse_backup_destination(&self) {
        let default_name = self
            .workspace
            .borrow()
            .current_project()
            .map(|p| format!("{}.housecat", p.name.to_lowercase().replace(' ', "-")))
            .unwrap_or_else(|| "project-backup.housecat".to_string());
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Save HouseCat project backup")
            .set_file_name(&default_name)
            .add_filter("HouseCat archive", &["housecat", "zip"])
            .save_file()
        {
            self.window
                .set_backup_path(path.to_string_lossy().as_ref().into());
        }
    }

    pub fn run_project_backup(&self, dry_run: bool) {
        let dest = self.window.get_backup_path().trim().to_string();
        if dest.is_empty() {
            self.window
                .set_backup_result("Choose where to save the backup archive first.".into());
            self.window.set_backup_failed(true);
            return;
        }
        if !self.flush() {
            return;
        }
        match self.workspace.borrow_mut().run_action_with(
            "project_backup",
            &[("destination".to_string(), dest)],
            dry_run,
        ) {
            Ok(val) => {
                let msg = if dry_run {
                    format!(
                        "Preview (nothing written): format {} · {} file(s) · {} kit(s). Master TM excluded.",
                        val["format"], val["files"], val["kits"]
                    )
                } else {
                    format!(
                        "Backup saved to {} ({} archive members). Master TM was not included.",
                        val["destination"].as_str().unwrap_or_default(),
                        val["members"]
                    )
                };
                self.window.set_backup_result(msg.into());
                self.window.set_backup_failed(false);
            }
            Err(error) => {
                self.window.set_backup_result(error.into());
                self.window.set_backup_failed(true);
            }
        }
    }

    pub fn browse_restore_archive(&self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Choose a HouseCat backup archive to restore")
            .add_filter("HouseCat archive", &["housecat", "zip"])
            .pick_file()
        {
            self.window
                .set_restore_path(path.to_string_lossy().as_ref().into());
        }
    }

    pub fn run_project_restore(&self, dry_run: bool) {
        let archive = self.window.get_restore_path().trim().to_string();
        if archive.is_empty() {
            self.window
                .set_restore_result("Choose a backup archive file first.".into());
            self.window.set_restore_failed(true);
            return;
        }
        let result = self.workspace.borrow_mut().run_action_with(
            "project_restore",
            &[("archive".to_string(), archive)],
            dry_run,
        );
        match result {
            Ok(val) => {
                let msg = if dry_run {
                    format!(
                        "Valid format-{} archive ({} tables, {} assets). Safe to restore.",
                        val["format"],
                        val["tables"].as_u64().unwrap_or(0),
                        val["assets"].as_u64().unwrap_or(0)
                    )
                } else {
                    let _ = self.workspace.borrow_mut().refresh_projects();
                    self.refresh_lists();
                    format!(
                        "Restored project {} from archive.",
                        val["project_id"].as_str().unwrap_or_default()
                    )
                };
                self.window.set_restore_result(msg.into());
                self.window.set_restore_failed(false);
            }
            Err(error) => {
                self.window.set_restore_result(error.into());
                self.window.set_restore_failed(true);
            }
        }
    }

    pub fn browse_relocate_kit(&self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Locate the Byron kit folder on this computer")
            .pick_folder()
        {
            self.window
                .set_relocate_path(folder.to_string_lossy().as_ref().into());
        }
    }

    pub fn run_relocate_kit(&self) {
        let folder = self.window.get_relocate_path().trim().to_string();
        if folder.is_empty() {
            self.window
                .set_relocate_result("Choose the kit folder on this computer first.".into());
            self.window.set_relocate_failed(true);
            return;
        }
        let kit_id = self.kits.borrow().current_id().map(str::to_string).or_else(|| {
            let project = self.workspace.borrow().current_project().map(|p| p.id)?;
            let listed = self
                .workspace
                .borrow()
                .action("kit_list", json!({ "project_id": project }))
                .ok()?;
            listed["kits"]
                .as_array()?
                .first()?
                .get("kit_id")?
                .as_str()
                .map(str::to_string)
        });
        let Some(kit_id) = kit_id else {
            self.window
                .set_relocate_result("No imported Byron kit in this project.".into());
            self.window.set_relocate_failed(true);
            return;
        };
        match self
            .workspace
            .borrow()
            .action("kit_relocate", json!({ "kit_id": kit_id, "folder": folder }))
        {
            Ok(_) => {
                self.window
                    .set_relocate_result("Kit folder relocated and SHA-256 verified.".into());
                self.window.set_relocate_failed(false);
                self.refresh_storylines();
            }
            Err(error) => {
                self.window.set_relocate_result(error.into());
                self.window.set_relocate_failed(true);
            }
        }
    }

    pub fn browse_obsidian_export(&self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose destination folder for Obsidian reference vault")
            .pick_folder()
        {
            self.window
                .set_obsidian_export_path(folder.to_string_lossy().as_ref().into());
        }
    }

    pub fn run_obsidian_export(&self, dry_run: bool) {
        let dir = self.window.get_obsidian_export_path().trim().to_string();
        if dir.is_empty() {
            self.window
                .set_obsidian_export_result("Choose a destination folder first.".into());
            self.window.set_obsidian_export_failed(true);
            return;
        }
        if !self.flush() {
            return;
        }
        match self.workspace.borrow_mut().run_action_with(
            "obsidian_export",
            &[("output_dir".to_string(), dir)],
            dry_run,
        ) {
            Ok(val) => {
                let prefix = if dry_run { "Preview (nothing written): " } else { "Exported: " };
                let msg = format!("{prefix}{}", crate::workspace::describe_result(&val));
                self.window.set_obsidian_export_result(msg.into());
                self.window.set_obsidian_export_failed(false);
            }
            Err(error) => {
                self.window.set_obsidian_export_result(error.into());
                self.window.set_obsidian_export_failed(true);
            }
        }
    }

    pub fn browse_obsidian_import(&self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose Obsidian vault folder to import")
            .pick_folder()
        {
            self.window
                .set_obsidian_import_path(folder.to_string_lossy().as_ref().into());
        }
    }

    pub fn run_obsidian_import(&self, dry_run: bool) {
        let dir = self.window.get_obsidian_import_path().trim().to_string();
        if dir.is_empty() {
            self.window
                .set_obsidian_import_result("Choose an Obsidian vault folder first.".into());
            self.window.set_obsidian_import_failed(true);
            return;
        }
        if !self.flush() {
            return;
        }
        match self.workspace.borrow_mut().run_action_with(
            "obsidian_import",
            &[("vault_dir".to_string(), dir)],
            dry_run,
        ) {
            Ok(val) => {
                let prefix = if dry_run { "Preview (nothing written): " } else { "Imported: " };
                let msg = format!("{prefix}{}", crate::workspace::describe_result(&val));
                self.window.set_obsidian_import_result(msg.into());
                self.window.set_obsidian_import_failed(false);
            }
            Err(error) => {
                self.window.set_obsidian_import_result(error.into());
                self.window.set_obsidian_import_failed(true);
            }
        }
    }
}
