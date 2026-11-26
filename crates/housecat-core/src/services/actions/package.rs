//! Studio / agency translation package actions (journey H-07).

use serde_json::Value;

use super::{
    from_context, optional, required, to_value, write, Action, Args, Context, Db, Failure,
    ParamKind, NEXT_PROJECT, NEXT_RETRY, PROJECT,
};
use crate::services::agency_package::{self, AgencyPackageError};

pub(super) const ACTIONS: &[Action] = &[
    Action {
        spec: write(
            "package_import",
            "Import an agency translation package",
            "Import a studio/agency translation package (`.sdlppx`, `.mqxlz`, `.wsxz`, or \
             ZIP-bundled XLIFF/SDLXLIFF) into a project. Validates against zip-slip and hostile \
             entries, preserves the original archive for lossless return export, and imports every \
             bilingual member as a project file. Safe to repeat (`changed: false` when the exact \
             package is already imported). Returns `package_id`, `kind`, `bilingual_members` and \
             `total_segments`.",
            "H-07",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required(
                    "package_path",
                    ParamKind::Path,
                    "Path to the `.sdlppx`, `.mqxlz`, `.wsxz`, or `.zip` package file",
                ),
            ],
        ),
        run: package_import,
    },
    Action {
        spec: write(
            "package_export",
            "Export a return agency translation package",
            "Build a lossless return package (`.sdlrpx`, `.mqxlz`, `.wsxz`, or `.zip`) for an \
             imported agency package: copies every non-bilingual member byte-for-byte from the \
             original archive and splices translated bilingual files back into their exact paths. \
             Never writes into any `.byron` folder. Returns `output_path`, `updated_members`, \
             `preserved_members` and `changed`.",
            "H-07",
            &[
                from_context("project_id", Context::Project, PROJECT),
                required(
                    "package_id",
                    ParamKind::Text,
                    "The package id returned by package_import (e.g. `pkg-...`)",
                ),
                required(
                    "output_path",
                    ParamKind::Path,
                    "Destination path for the return package (outside any `.byron` folder)",
                ),
                optional(
                    "original_package_path",
                    ParamKind::Path,
                    "Optional path to the original package archive (used after project restore on another machine; verified by SHA-256)",
                ),
            ],
        ),
        run: package_export,
    },
];

fn package_failure(error: AgencyPackageError) -> Failure {
    let next = match &error {
        AgencyPackageError::ProjectNotFound(_) => NEXT_PROJECT,
        AgencyPackageError::PackageNotFound(_) => {
            "Import a package with package_import first, and pass its `package_id`."
        }
        AgencyPackageError::FileMissing(_) => {
            "Check that the package file exists and is readable, then try again."
        }
        AgencyPackageError::InvalidArchive(_) | AgencyPackageError::Zip(_) => {
            "Provide a valid, unmodified ZIP-based agency package (`.sdlppx`, `.mqxlz`, `.wsxz`, or `.zip`)."
        }
        AgencyPackageError::NoTranslatableMembers(_) => {
            "Check that the package contains `.sdlxliff`, `.xlf`, `.xliff`, or `.mqxliff` files."
        }
        AgencyPackageError::ByronGuard(_) => {
            "Choose an `output_path` outside every `.byron` folder and imported kit folder."
        }
        _ => NEXT_RETRY,
    };
    Failure::new(error.to_string(), next)
}

fn package_import(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let package_path = args.path("package_path");
    let report = agency_package::import_agency_package(
        db,
        project_id,
        &package_path,
        args.actor,
        args.dry_run,
    )
    .map_err(package_failure)?;
    to_value(&report)
}

fn package_export(db: &Db, args: &Args<'_>) -> Result<Value, Failure> {
    let project_id = args.uuid("project_id");
    let package_id = args.text("package_id").unwrap_or_default();
    let output_path = args.path("output_path");
    let original_package_path = args.text("original_package_path").map(|_| args.path("original_package_path"));
    let report = agency_package::export_agency_package(
        db,
        project_id,
        package_id,
        &output_path,
        original_package_path.as_deref(),
        args.dry_run,
    )
    .map_err(package_failure)?;
    to_value(&report)
}
