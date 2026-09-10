//! Glossary repository

use rusqlite::{params, OptionalExtension, Row};
use uuid::Uuid;

use crate::models::{Glossary, GlossaryEntry, LanguageCode, PartOfSpeech, TermStatus};

use super::{Database, DbResult};

/// Glossary Repository
pub struct GlossaryRepository<'a> {
    db: &'a Database,
}

impl<'a> GlossaryRepository<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self { db }
    }

    // =========================================================
    // Glossary CRUD
    // =========================================================

    /// Create a new glossary
    pub fn create_glossary(&self, glossary: &Glossary) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            r#"
            INSERT INTO glossaries 
            (id, name, description, source_lang, target_lang, created_at, modified_at, entry_count, subject, client_id)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                glossary.id.to_string(),
                glossary.name,
                glossary.description,
                glossary.source_lang.as_str(),
                glossary.target_lang.as_str(),
                glossary.created_at.to_rfc3339(),
                glossary.modified_at.to_rfc3339(),
                glossary.entry_count,
                glossary.subject,
                glossary.client_id.map(|id| id.to_string()),
            ],
        )?;
        Ok(())
    }

    /// Get glossary by ID
    pub fn get_glossary(&self, id: &Uuid) -> DbResult<Option<Glossary>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM glossaries WHERE id = ?",
                [id.to_string()],
                Self::row_to_glossary,
            )
            .optional()?;
        Ok(result)
    }

    /// List all glossaries
    pub fn list_glossaries(&self) -> DbResult<Vec<Glossary>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare("SELECT * FROM glossaries ORDER BY name")?;
        let glossaries = stmt
            .query_map([], Self::row_to_glossary)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(glossaries)
    }

    /// List glossaries by language pair
    pub fn list_glossaries_by_lang(
        &self,
        source_lang: &str,
        target_lang: &str,
    ) -> DbResult<Vec<Glossary>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM glossaries WHERE source_lang = ? AND target_lang = ? ORDER BY name",
        )?;
        let glossaries = stmt
            .query_map([source_lang, target_lang], Self::row_to_glossary)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(glossaries)
    }

    /// Update glossary
    pub fn update_glossary(&self, glossary: &Glossary) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            r#"
            UPDATE glossaries 
            SET name = ?, description = ?, modified_at = ?, entry_count = ?, subject = ?
            WHERE id = ?
            "#,
            params![
                glossary.name,
                glossary.description,
                glossary.modified_at.to_rfc3339(),
                glossary.entry_count,
                glossary.subject,
                glossary.id.to_string(),
            ],
        )?;
        Ok(())
    }

    /// Delete glossary
    pub fn delete_glossary(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute("DELETE FROM glossaries WHERE id = ?", [id.to_string()])?;
        Ok(())
    }

    // =========================================================
    // Glossary Entry CRUD
    // =========================================================

    /// Add entry to glossary
    pub fn add_entry(&self, entry: &GlossaryEntry) -> DbResult<()> {
        let conn = self.db.get()?;
        
        conn.execute(
            r#"
            INSERT INTO glossary_entries 
            (id, glossary_id, source_term, target_term, pos, status, source_definition, target_definition,
             source_example, target_example, forbidden_terms, source_synonyms, target_synonyms,
             subject, notes, case_sensitive, exact_match, created_at, modified_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
            params![
                entry.id.to_string(),
                entry.glossary_id.to_string(),
                entry.source_term,
                entry.target_term,
                entry.pos.map(|p| pos_to_str(&p)),
                status_to_str(&entry.status),
                entry.source_definition,
                entry.target_definition,
                entry.source_example,
                entry.target_example,
                serde_json::to_string(&entry.forbidden_terms).ok(),
                serde_json::to_string(&entry.source_synonyms).ok(),
                serde_json::to_string(&entry.target_synonyms).ok(),
                entry.subject,
                entry.notes,
                entry.case_sensitive,
                entry.exact_match,
                entry.created_at.to_rfc3339(),
                entry.modified_at.to_rfc3339(),
            ],
        )?;

        // Update entry count
        conn.execute(
            "UPDATE glossaries SET entry_count = entry_count + 1, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
            [entry.glossary_id.to_string()],
        )?;

        Ok(())
    }

    /// Insert many entries into one glossary in a single transaction.
    ///
    /// A validation or late insertion failure rolls the whole batch back —
    /// an import must not leave a seemingly successful partial glossary.
    /// Every entry must belong to the same glossary.
    pub fn bulk_add_entries(&self, entries: &[GlossaryEntry]) -> DbResult<usize> {
        if entries.is_empty() {
            return Ok(0);
        }

        let mut conn = self.db.get()?;
        let tx = conn.transaction()?;

        {
            let mut stmt = tx.prepare(
                r#"
                INSERT INTO glossary_entries
                (id, glossary_id, source_term, target_term, pos, status, source_definition, target_definition,
                 source_example, target_example, forbidden_terms, source_synonyms, target_synonyms,
                 subject, notes, case_sensitive, exact_match, created_at, modified_at)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                "#,
            )?;

            for entry in entries {
                stmt.execute(params![
                    entry.id.to_string(),
                    entry.glossary_id.to_string(),
                    entry.source_term,
                    entry.target_term,
                    entry.pos.map(|p| pos_to_str(&p)),
                    status_to_str(&entry.status),
                    entry.source_definition,
                    entry.target_definition,
                    entry.source_example,
                    entry.target_example,
                    serde_json::to_string(&entry.forbidden_terms).ok(),
                    serde_json::to_string(&entry.source_synonyms).ok(),
                    serde_json::to_string(&entry.target_synonyms).ok(),
                    entry.subject,
                    entry.notes,
                    entry.case_sensitive,
                    entry.exact_match,
                    entry.created_at.to_rfc3339(),
                    entry.modified_at.to_rfc3339(),
                ])?;
            }
        }

        let glossary_id = entries[0].glossary_id.to_string();
        tx.execute(
            "UPDATE glossaries SET entry_count = entry_count + ?, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
            params![entries.len() as i64, glossary_id],
        )?;

        tx.commit()?;
        Ok(entries.len())
    }

    /// Get entry by ID
    pub fn get_entry(&self, id: &Uuid) -> DbResult<Option<GlossaryEntry>> {
        let conn = self.db.get()?;
        let result = conn
            .query_row(
                "SELECT * FROM glossary_entries WHERE id = ?",
                [id.to_string()],
                Self::row_to_entry,
            )
            .optional()?;
        Ok(result)
    }

    /// List entries in a glossary
    pub fn list_entries(&self, glossary_id: &Uuid) -> DbResult<Vec<GlossaryEntry>> {
        let conn = self.db.get()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM glossary_entries WHERE glossary_id = ? ORDER BY source_term",
        )?;
        let entries = stmt
            .query_map([glossary_id.to_string()], Self::row_to_entry)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(entries)
    }

    /// Search entries by source term
    pub fn search_entries(
        &self,
        glossary_ids: &[Uuid],
        query: &str,
    ) -> DbResult<Vec<GlossaryEntry>> {
        if glossary_ids.is_empty() {
            return Ok(Vec::new());
        }

        let conn = self.db.get()?;
        let placeholders = glossary_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let sql = format!(
            r#"
            SELECT * FROM glossary_entries 
            WHERE glossary_id IN ({placeholders}) AND source_term LIKE ?
            ORDER BY source_term
            "#
        );

        let mut stmt = conn.prepare(&sql)?;
        
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = glossary_ids
            .iter()
            .map(|id| Box::new(id.to_string()) as Box<dyn rusqlite::ToSql>)
            .collect();
        params.push(Box::new(format!("%{query}%")));

        let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();
        
        let entries = stmt
            .query_map(param_refs.as_slice(), Self::row_to_entry)?
            .collect::<Result<Vec<_>, _>>()?;
        
        Ok(entries)
    }

    /// Find entries that match in a text
    pub fn find_matching_entries(
        &self,
        glossary_ids: &[Uuid],
        text: &str,
    ) -> DbResult<Vec<GlossaryEntry>> {
        if glossary_ids.is_empty() {
            return Ok(Vec::new());
        }

        // Get all entries and filter in Rust for complex matching logic
        let conn = self.db.get()?;
        let placeholders = glossary_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let sql = format!(
            "SELECT * FROM glossary_entries WHERE glossary_id IN ({placeholders}) AND status = 'approved'"
        );

        let mut stmt = conn.prepare(&sql)?;
        let params: Vec<String> = glossary_ids.iter().map(|id| id.to_string()).collect();
        let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p as &dyn rusqlite::ToSql).collect();
        
        let entries = stmt
            .query_map(param_refs.as_slice(), Self::row_to_entry)?
            .collect::<Result<Vec<_>, _>>()?;
        
        // Filter to entries that match in text
        let matching: Vec<GlossaryEntry> = entries
            .into_iter()
            .filter(|entry| entry.matches_in(text).is_some())
            .collect();
        
        Ok(matching)
    }

    /// Update entry
    pub fn update_entry(&self, entry: &GlossaryEntry) -> DbResult<()> {
        let conn = self.db.get()?;
        conn.execute(
            r#"
            UPDATE glossary_entries 
            SET source_term = ?, target_term = ?, pos = ?, status = ?, source_definition = ?,
                target_definition = ?, source_example = ?, target_example = ?, forbidden_terms = ?,
                source_synonyms = ?, target_synonyms = ?, subject = ?, notes = ?,
                case_sensitive = ?, exact_match = ?, modified_at = ?
            WHERE id = ?
            "#,
            params![
                entry.source_term,
                entry.target_term,
                entry.pos.map(|p| pos_to_str(&p)),
                status_to_str(&entry.status),
                entry.source_definition,
                entry.target_definition,
                entry.source_example,
                entry.target_example,
                serde_json::to_string(&entry.forbidden_terms).ok(),
                serde_json::to_string(&entry.source_synonyms).ok(),
                serde_json::to_string(&entry.target_synonyms).ok(),
                entry.subject,
                entry.notes,
                entry.case_sensitive,
                entry.exact_match,
                entry.modified_at.to_rfc3339(),
                entry.id.to_string(),
            ],
        )?;
        Ok(())
    }

    /// Delete entry
    pub fn delete_entry(&self, id: &Uuid) -> DbResult<()> {
        let conn = self.db.get()?;
        
        // Get glossary_id first
        let glossary_id: String = conn.query_row(
            "SELECT glossary_id FROM glossary_entries WHERE id = ?",
            [id.to_string()],
            |row| row.get(0),
        )?;
        
        conn.execute(
            "DELETE FROM glossary_entries WHERE id = ?",
            [id.to_string()],
        )?;

        // Update entry count
        conn.execute(
            "UPDATE glossaries SET entry_count = entry_count - 1, modified_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
            [glossary_id],
        )?;

        Ok(())
    }

    // =========================================================
    // Helper functions
    // =========================================================

    fn row_to_glossary(row: &Row) -> rusqlite::Result<Glossary> {
        Ok(Glossary {
            id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
            name: row.get(1)?,
            description: row.get(2)?,
            source_lang: LanguageCode::new_unchecked(&row.get::<_, String>(3)?),
            target_lang: LanguageCode::new_unchecked(&row.get::<_, String>(4)?),
            created_at: crate::db::parse_datetime(&row.get::<_, String>(5)?),
            modified_at: crate::db::parse_datetime(&row.get::<_, String>(6)?),
            entry_count: row.get::<_, i64>(7)? as u32,
            subject: row.get(8)?,
            client_id: row
                .get::<_, Option<String>>(9)?
                .and_then(|s| Uuid::parse_str(&s).ok()),
        })
    }

    fn row_to_entry(row: &Row) -> rusqlite::Result<GlossaryEntry> {
        Ok(GlossaryEntry {
            id: Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
            glossary_id: Uuid::parse_str(&row.get::<_, String>(1)?).unwrap(),
            source_term: row.get(2)?,
            target_term: row.get(3)?,
            pos: row.get::<_, Option<String>>(4)?.map(|s| str_to_pos(&s)),
            status: str_to_status(&row.get::<_, String>(5)?),
            source_definition: row.get(6)?,
            target_definition: row.get(7)?,
            source_example: row.get(8)?,
            target_example: row.get(9)?,
            forbidden_terms: row
                .get::<_, Option<String>>(10)?
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
            source_synonyms: row
                .get::<_, Option<String>>(11)?
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
            target_synonyms: row
                .get::<_, Option<String>>(12)?
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default(),
            subject: row.get(13)?,
            notes: row.get(14)?,
            case_sensitive: row.get(15)?,
            exact_match: row.get(16)?,
            created_at: crate::db::parse_datetime(&row.get::<_, String>(17)?),
            modified_at: crate::db::parse_datetime(&row.get::<_, String>(18)?),
        })
    }
}

pub(crate) fn pos_to_str(pos: &PartOfSpeech) -> &'static str {
    match pos {
        PartOfSpeech::Noun => "noun",
        PartOfSpeech::Verb => "verb",
        PartOfSpeech::Adjective => "adjective",
        PartOfSpeech::Adverb => "adverb",
        PartOfSpeech::Pronoun => "pronoun",
        PartOfSpeech::Preposition => "preposition",
        PartOfSpeech::Conjunction => "conjunction",
        PartOfSpeech::Interjection => "interjection",
        PartOfSpeech::Article => "article",
        PartOfSpeech::Determiner => "determiner",
        PartOfSpeech::Abbreviation => "abbreviation",
        PartOfSpeech::Phrase => "phrase",
        PartOfSpeech::Other => "other",
    }
}

pub(crate) fn str_to_pos(s: &str) -> PartOfSpeech {
    match s {
        "noun" => PartOfSpeech::Noun,
        "verb" => PartOfSpeech::Verb,
        "adjective" => PartOfSpeech::Adjective,
        "adverb" => PartOfSpeech::Adverb,
        "pronoun" => PartOfSpeech::Pronoun,
        "preposition" => PartOfSpeech::Preposition,
        "conjunction" => PartOfSpeech::Conjunction,
        "interjection" => PartOfSpeech::Interjection,
        "article" => PartOfSpeech::Article,
        "determiner" => PartOfSpeech::Determiner,
        "abbreviation" => PartOfSpeech::Abbreviation,
        "phrase" => PartOfSpeech::Phrase,
        _ => PartOfSpeech::Other,
    }
}

fn status_to_str(status: &TermStatus) -> &'static str {
    match status {
        TermStatus::Approved => "approved",
        TermStatus::Pending => "pending",
        TermStatus::Deprecated => "deprecated",
        TermStatus::Forbidden => "forbidden",
    }
}

fn str_to_status(s: &str) -> TermStatus {
    match s {
        "approved" => TermStatus::Approved,
        "pending" => TermStatus::Pending,
        "deprecated" => TermStatus::Deprecated,
        "forbidden" => TermStatus::Forbidden,
        _ => TermStatus::Approved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_glossary_crud() {
        let db = Database::in_memory().unwrap();
        let repo = GlossaryRepository::new(&db);

        let glossary = Glossary::new(
            "Test Glossary".to_string(),
            LanguageCode::new_unchecked("en-US"),
            LanguageCode::new_unchecked("ja-JP"),
        );

        repo.create_glossary(&glossary).unwrap();
        
        let loaded = repo.get_glossary(&glossary.id).unwrap().unwrap();
        assert_eq!(loaded.name, "Test Glossary");
    }

    #[test]
    fn test_entry_crud() {
        let db = Database::in_memory().unwrap();
        let repo = GlossaryRepository::new(&db);

        let glossary = Glossary::new(
            "Test".to_string(),
            LanguageCode::new_unchecked("en"),
            LanguageCode::new_unchecked("ja"),
        );
        repo.create_glossary(&glossary).unwrap();

        let entry = GlossaryEntry::new(
            glossary.id,
            "computer".to_string(),
            "コンピュータ".to_string(),
        );
        repo.add_entry(&entry).unwrap();

        let loaded = repo.get_entry(&entry.id).unwrap().unwrap();
        assert_eq!(loaded.source_term, "computer");
    }
}
