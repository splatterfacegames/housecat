//! HouseCat Story Lines view (Translator.png, GofKit.png, journey X-01):
//! projects an imported Byron translator kit onto jethaForge's read-only
//! `ThreadMap` and `ThreadGrid`.
//!
//! Reads only through `kit_story_lines` (never writes into any `.byron` kit
//! folder) and uses strictly story/translation vocabulary (thread, beat,
//! shared scene, kit bound, withheld, load-bearing, foreshadow).

use std::collections::{BTreeMap, HashMap};

use housecat_core::services::byron_kit_ext::{
    KitStoryLines, StoryLineBeat, StoryLineNote, StoryLineScene,
};
use serde_json::json;
use slint::{Color, ModelRc, SharedString, VecModel};
use tools_frontend_slint::{Palette, Rgba8};

use crate::{
    App, MapBand, MapBeat, MapBeatKind, MapNote, MapSharedScene, MapSpan, MapSpanStyle, MapThread,
    StoryInspectorNote, StoryInspectorThread,
};

#[derive(Default)]
pub struct StoryLinesState {
    pub data: Option<KitStoryLines>,
    /// Scene id selected by clicking a beat or shared scene (for Go to segments / Ask author).
    pub active_scene_id: Option<String>,
    /// File id corresponding to `active_scene_id` in the HouseCat project.
    pub active_file_id: Option<uuid::Uuid>,
    /// First Byron chunk id for `active_scene_id` (for "Ask the author").
    pub active_chunk_id: Option<String>,
    /// Map from place id (shared scene id or marker id) -> scene id.
    place_to_scene: HashMap<String, String>,
}

fn color_of(rgba: Rgba8) -> Color {
    Color::from_argb_u8(rgba.a, rgba.r, rgba.g, rgba.b)
}

fn thread_palette_color(palette: &Palette, index: usize) -> Color {
    let slot = match index % 8 {
        0 => palette.thread_1,
        1 => palette.thread_2,
        2 => palette.thread_3,
        3 => palette.thread_4,
        4 => palette.thread_5,
        5 => palette.thread_6,
        6 => palette.thread_7,
        _ => palette.thread_8,
    };
    color_of(slot)
}

/// Extract the numeric chapter number from a Byron position like `1.12.3` or `1.12.3.1`.
fn chapter_of(position: &str) -> Option<u32> {
    let mut parts = position.split('.');
    let _book = parts.next()?;
    parts.next()?.parse::<u32>().ok()
}

/// Format a human-friendly header pill like `"Kit · through ch 12 · read-only"`.
pub fn format_kit_pill(bound_label: &str, max_chapter: Option<u32>) -> String {
    if let Some(ch) = max_chapter {
        return format!("Kit · through ch {ch} · read-only");
    }
    if let Some((_, pos)) = bound_label.split_once('@')
        && let Some(ch) = chapter_of(pos.trim())
    {
        return format!("Kit · through ch {ch} · read-only");
    }
    "Kit · read-only".to_string()
}

impl App {
    /// Load Story Lines for the project's active (or first) imported Byron kit.
    pub fn refresh_storylines(&self) {
        let kit_id = {
            let kits = self.kits.borrow();
            kits.current_id().map(str::to_string)
        }
        .or_else(|| {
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
            self.clear_storylines();
            return;
        };

        let result = self
            .workspace
            .borrow()
            .action("kit_story_lines", json!({ "kit_id": kit_id }));
        match result {
            Ok(value) => match serde_json::from_value::<KitStoryLines>(value) {
                Ok(data) => self.apply_storylines(data),
                Err(error) => {
                    self.clear_storylines();
                    drop(self.toasts.error(format!("Story Lines data error: {error}")));
                }
            },
            Err(error) => {
                self.clear_storylines();
                drop(self.toasts.error(error));
            }
        }
    }

    pub fn clear_storylines(&self) {
        *self.storylines.borrow_mut() = StoryLinesState::default();
        self.window.set_storylines_has_kit(false);
        self.window.set_storylines_kit_label("".into());
        self.window.set_storylines_columns(ModelRc::default());
        self.window.set_storylines_bands(ModelRc::default());
        self.window.set_storylines_threads(ModelRc::default());
        self.window.set_storylines_spans(ModelRc::default());
        self.window.set_storylines_beats(ModelRc::default());
        self.window.set_storylines_shared(ModelRc::default());
        self.window.set_storylines_notes(ModelRc::default());
        self.window.set_storylines_kit_bound(-1.0);
        self.window.set_storylines_bound_label("".into());
        self.window.set_storylines_after_label("".into());
        self.window.set_storylines_inspector_threads(ModelRc::default());
        self.window.set_storylines_inspector_notes(ModelRc::default());
        self.window.set_storylines_can_go(false);
        self.window.set_storylines_can_ask(false);
    }

    /// Project a `KitStoryLines` payload into `ThreadMap` / `ThreadGrid` properties.
    pub fn apply_storylines(&self, data: KitStoryLines) {
        let palette = self.theme().palette();

        // Determine columns by chapter numbers (1..=max_chapter) so the map mirrors
        // Translator.png / GofKit.png; fall back to scene positions if chapters are absent.
        let mut chapters: Vec<u32> = Vec::new();
        for scene in &data.scenes {
            if let Some(ch) = chapter_of(&scene.position) {
                chapters.push(ch);
            }
        }
        for thread in &data.threads {
            for pos in thread
                .opened_at
                .iter()
                .chain(thread.paid_at.iter())
                .chain(thread.span_start.iter())
                .chain(thread.span_end.iter())
            {
                if let Some(ch) = chapter_of(pos) {
                    chapters.push(ch);
                }
            }
            for beat in &thread.beats {
                if let Some(ch) = chapter_of(&beat.position) {
                    chapters.push(ch);
                }
            }
        }
        let max_chapter = chapters.iter().copied().max();
        let (columns, col_of_pos): (Vec<SharedString>, Box<dyn Fn(&str) -> f32>) =
            if let Some(max_ch) = max_chapter {
                let cols = (1..=max_ch).map(|c| SharedString::from(c.to_string())).collect();
                let mapper = move |pos: &str| -> f32 {
                    chapter_of(pos)
                        .map(|c| c.saturating_sub(1).min(max_ch.saturating_sub(1)) as f32)
                        .unwrap_or(0.0)
                };
                (cols, Box::new(mapper))
            } else {
                let mut pos_map: BTreeMap<String, usize> = BTreeMap::new();
                for (i, s) in data.scenes.iter().enumerate() {
                    pos_map.entry(s.position.clone()).or_insert(i);
                }
                let cols: Vec<SharedString> =
                    pos_map.keys().map(|p| SharedString::from(p.as_str())).collect();
                let mapper = move |pos: &str| -> f32 {
                    pos_map.get(pos).copied().unwrap_or(0) as f32
                };
                (cols, Box::new(mapper))
            };

        let col_count = columns.len().max(1);
        let bound_col = (col_count as f32) - 0.5;
        let bound_label = match max_chapter {
            Some(ch) => format!("Kit ends after ch {ch}"),
            None => format!("Kit ends at {}", data.bound_label),
        };
        let after_label = match max_chapter {
            Some(ch) => format!("{} and later not in this kit", ch + 1),
            None => "Later not in this kit".to_string(),
        };

        // Subtle bands: Part I / Part II split when there are >= 6 columns.
        let mut bands = Vec::new();
        if col_count >= 6 {
            let split = (col_count / 2) as f32;
            bands.push(MapBand {
                from: 0.0,
                to: (split - 1.0).max(0.0),
                label: format!("Part I · {}", data.label).into(),
                shaded: true,
            });
            bands.push(MapBand {
                from: split,
                to: (col_count - 1) as f32,
                label: "Part II".into(),
                shaded: false,
            });
        } else if col_count > 0 {
            bands.push(MapBand {
                from: 0.0,
                to: (col_count - 1) as f32,
                label: data.label.clone().into(),
                shaded: true,
            });
        }

        // Map threads + index lookup
        let mut thread_index: HashMap<String, i32> = HashMap::new();
        let mut map_threads = Vec::with_capacity(data.threads.len());
        for (idx, thread) in data.threads.iter().enumerate() {
            thread_index.insert(thread.id.clone(), idx as i32);
            let label = if thread.title.trim().is_empty() || thread.title.contains("[unrevealed") {
                format!("Thread {} · name withheld", idx + 1)
            } else {
                thread.title.clone()
            };
            let summary = format!(
                "{}, {} beat{}",
                label,
                thread.beats.len(),
                if thread.beats.len() == 1 { "" } else { "s" }
            );
            map_threads.push(MapThread {
                id: thread.id.clone().into(),
                label: label.into(),
                color: thread_palette_color(palette, idx),
                summary: summary.into(),
            });
        }

        // Map spans, beats, and shared scenes
        let mut map_spans = Vec::new();
        let mut map_beats = Vec::new();
        let mut map_shared = Vec::new();
        let mut place_to_scene: HashMap<String, String> = HashMap::new();

        // Shared scenes first so we know which (thread, col) slots are already represented by a shared pill
        let mut shared_slots: HashMap<(i32, i32), String> = HashMap::new();
        for shared in &data.shared_scenes {
            let col = col_of_pos(&shared.position);
            let mut tids: Vec<i32> = shared
                .thread_ids
                .iter()
                .filter_map(|id| thread_index.get(id).copied())
                .collect();
            tids.sort_unstable();
            tids.dedup();
            if tids.len() >= 2 {
                let place_id = format!("scene:{}", shared.scene_id);
                place_to_scene.insert(place_id.clone(), shared.scene_id.clone());
                for &tid in &tids {
                    shared_slots.insert((tid, col.round() as i32), place_id.clone());
                }
                let title = if shared.title.is_empty() {
                    format!("Scene {}", shared.position)
                } else {
                    shared.title.clone()
                };
                map_shared.push(MapSharedScene {
                    id: place_id.into(),
                    at: col,
                    threads: ModelRc::new(VecModel::from(tids)),
                    label: format!("Shared scene, {}: {}", shared.position, title).into(),
                    text: title.into(),
                });
            }
        }

        for (idx, thread) in data.threads.iter().enumerate() {
            let tid = idx as i32;
            let start_col = thread
                .opened_at
                .as_deref()
                .or(thread.span_start.as_deref())
                .map(&col_of_pos)
                .unwrap_or(0.0);
            let is_paid = thread.status.eq_ignore_ascii_case("paid") || thread.paid_at.is_some();
            let is_dropped = thread.status.eq_ignore_ascii_case("dropped");
            let end_col = if is_paid {
                thread
                    .paid_at
                    .as_deref()
                    .or(thread.span_end.as_deref())
                    .map(&col_of_pos)
                    .unwrap_or(bound_col - 0.5)
            } else if is_dropped {
                thread
                    .span_end
                    .as_deref()
                    .map(&col_of_pos)
                    .unwrap_or(start_col)
            } else {
                // Still open at kit bound: draw straight through to the kit bound line!
                bound_col
            };
            let to_col = end_col.max(start_col);
            map_spans.push(MapSpan {
                thread: tid,
                from: start_col,
                to: to_col,
                style: MapSpanStyle::Written,
                fixed: false,
                lane: tid as f32,
            });
            // Threads still open past the kit bound show the muted continuation stub + `>` chevron.
            if !is_paid && !is_dropped {
                map_spans.push(MapSpan {
                    thread: tid,
                    from: bound_col,
                    to: bound_col + 0.55,
                    style: MapSpanStyle::Continues,
                    fixed: false,
                    lane: tid as f32,
                });
            }

            // Opening bar beat (unless a shared scene already sits there)
            if !shared_slots.contains_key(&(tid, start_col.round() as i32)) {
                let open_id = format!("open:{}", thread.id);
                if let Some(scene) = data
                    .scenes
                    .iter()
                    .find(|s| col_of_pos(&s.position).round() as i32 == start_col.round() as i32)
                {
                    place_to_scene.insert(open_id.clone(), scene.scene_id.clone());
                }
                map_beats.push(MapBeat {
                    id: open_id.into(),
                    thread: tid,
                    at: start_col,
                    kind: MapBeatKind::Raised,
                    planned: false,
                    label: format!("{} opens at ch {}", map_threads[idx].label, start_col as i32 + 1).into(),
                    text: "Opens".into(),
                });
            }

            // Individual beats from markers
            for beat in &thread.beats {
                let col = col_of_pos(&beat.position);
                if shared_slots.contains_key(&(tid, col.round() as i32)) {
                    continue;
                }
                let kind = if beat.kind.eq_ignore_ascii_case("payoff") {
                    MapBeatKind::Paid
                } else {
                    MapBeatKind::Beat
                };
                let beat_id = format!("beat:{}", beat.marker_id);
                if let Some(sid) = &beat.scene_id {
                    place_to_scene.insert(beat_id.clone(), sid.clone());
                }
                let text = if beat.note.is_empty() {
                    beat.kind.clone()
                } else {
                    beat.note.clone()
                };
                map_beats.push(MapBeat {
                    id: beat_id.into(),
                    thread: tid,
                    at: col,
                    kind,
                    planned: false,
                    label: format!("{}, {}: {}", map_threads[idx].label, beat.position, text).into(),
                    text: text.into(),
                });
            }

            // Paid / Dropped end bar
            if is_paid && !shared_slots.contains_key(&(tid, to_col.round() as i32)) {
                map_beats.push(MapBeat {
                    id: format!("paid:{}", thread.id).into(),
                    thread: tid,
                    at: to_col,
                    kind: MapBeatKind::Paid,
                    planned: false,
                    label: format!("{} paid off at ch {}", map_threads[idx].label, to_col as i32 + 1).into(),
                    text: "Paid".into(),
                });
            } else if is_dropped && !shared_slots.contains_key(&(tid, to_col.round() as i32)) {
                map_beats.push(MapBeat {
                    id: format!("drop:{}", thread.id).into(),
                    thread: tid,
                    at: to_col,
                    kind: MapBeatKind::Dropped,
                    planned: false,
                    label: format!("{} dropped at ch {}", map_threads[idx].label, to_col as i32 + 1).into(),
                    text: "Dropped".into(),
                });
            }
        }

        let withheld_count = data.withheld_labels.len();
        let banner = if withheld_count > 0 {
            format!(
                "From the author's kit ({}). Threads are cut at the kit's bound, and the author withheld {} name{} or note{}.",
                data.label,
                withheld_count,
                if withheld_count == 1 { "" } else { "s" },
                if withheld_count == 1 { "" } else { "s" },
            )
        } else {
            format!(
                "From the author's kit ({}). Threads are cut at the kit's bound — read-only.",
                data.label
            )
        };

        // Pick a rich initial selection (prefer first shared scene, else first beat).
        let initial_selected = map_shared
            .first()
            .map(|s| s.id.to_string())
            .or_else(|| map_beats.first().map(|b| b.id.to_string()))
            .unwrap_or_default();

        // Update header pill too
        let pill = format_kit_pill(&data.bound_label, max_chapter);

        self.window.set_storylines_has_kit(true);
        self.window.set_storylines_kit_label(data.label.clone().into());
        self.window.set_storylines_banner(banner.into());
        self.window.set_storylines_columns(ModelRc::new(VecModel::from(columns)));
        self.window.set_storylines_bands(ModelRc::new(VecModel::from(bands)));
        self.window.set_storylines_threads(ModelRc::new(VecModel::from(map_threads)));
        self.window.set_storylines_spans(ModelRc::new(VecModel::from(map_spans)));
        self.window.set_storylines_beats(ModelRc::new(VecModel::from(map_beats)));
        self.window.set_storylines_shared(ModelRc::new(VecModel::from(map_shared)));
        self.window.set_storylines_notes(ModelRc::new(VecModel::from(Vec::<MapNote>::new())));
        self.window.set_storylines_kit_bound(bound_col);
        self.window.set_storylines_bound_label(bound_label.into());
        self.window.set_storylines_after_label(after_label.into());
        self.window.set_storylines_selected(initial_selected.as_str().into());
        self.window.set_header_context_badge(pill.into());
        self.window.set_header_context_tone(crate::BadgeTone::Info);

        {
            let mut state = self.storylines.borrow_mut();
            state.data = Some(data);
            state.place_to_scene = place_to_scene;
        }
        if !initial_selected.is_empty() {
            self.select_storylines_item(&initial_selected);
        }
    }

    /// Populate the right-hand scene inspector when the translator selects a beat or shared scene.
    pub fn select_storylines_item(&self, place_id: &str) {
        let palette = self.theme().palette();
        let (kicker, title, subtitle, threads_out, notes_out, scene_id, file_id, chunk_id) = {
            let state = self.storylines.borrow();
            let Some(data) = state.data.as_ref() else { return };
            let scene_id = state
                .place_to_scene
                .get(place_id)
                .cloned()
                .or_else(|| place_id.strip_prefix("scene:").map(str::to_string))
                .or_else(|| data.scenes.first().map(|s| s.scene_id.clone()));

            let scene: Option<&StoryLineScene> = scene_id
                .as_deref()
                .and_then(|sid| data.scenes.iter().find(|s| s.scene_id == sid));

            let (kicker, title, subtitle, file_id) = match scene {
                Some(s) => {
                    let kind = if s.shared { "Shared scene" } else { "Scene" };
                    let ch = chapter_of(&s.position)
                        .map(|c| format!("chapter {c}"))
                        .unwrap_or_else(|| s.position.clone());
                    let kicker = format!("{kind} · {ch} · {} segments", s.segment_count);
                    let title = if s.title.is_empty() {
                        format!("Scene {}", s.position)
                    } else {
                        s.title.clone()
                    };
                    let subtitle = if s.shared {
                        format!("{} threads meet in this scene", s.thread_ids.len())
                    } else if s.segment_count > 0 {
                        format!("{} of {} segments translated", s.translated_count, s.segment_count)
                    } else {
                        String::new()
                    };
                    (kicker, title, subtitle, s.file_id)
                }
                None => (
                    "Story thread".to_string(),
                    data.label.clone(),
                    String::new(),
                    None,
                ),
            };

            // Threads touching this scene
            let mut inspector_threads = Vec::new();
            let mut first_chunk: Option<String> = None;
            for (idx, thread) in data.threads.iter().enumerate() {
                let touches = scene.is_some_and(|s| s.thread_ids.contains(&thread.id))
                    || thread.beats.iter().any(|b| {
                        format!("beat:{}", b.marker_id) == place_id
                            || scene_id.as_deref() == b.scene_id.as_deref()
                    });
                if !touches {
                    continue;
                }
                let matching_beat: Option<&StoryLineBeat> = thread
                    .beats
                    .iter()
                    .find(|b| format!("beat:{}", b.marker_id) == place_id)
                    .or_else(|| {
                        thread
                            .beats
                            .iter()
                            .find(|b| scene_id.as_deref() == b.scene_id.as_deref())
                    });
                if first_chunk.is_none() {
                    first_chunk = matching_beat.map(|b| b.chunk_id.clone());
                }
                let thread_title = if thread.title.trim().is_empty() || thread.title.contains("[unrevealed") {
                    format!("Thread {} · name withheld", idx + 1)
                } else {
                    thread.title.clone()
                };
                let summary = matching_beat
                    .map(|b| b.note.clone())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| {
                        if !thread.notes.is_empty() {
                            thread.notes.clone()
                        } else {
                            format!("Active in {}", scene.map(|s| s.position.as_str()).unwrap_or("this kit"))
                        }
                    });
                let meta = match matching_beat {
                    Some(b) => format!("{} · {}", b.kind, b.position),
                    None => format!("Status: {}", thread.status),
                };
                inspector_threads.push(StoryInspectorThread {
                    title: thread_title.into(),
                    summary: summary.into(),
                    meta: meta.into(),
                    color: thread_palette_color(palette, idx),
                });
            }

            // Load-bearing & withheld foreshadow notes for this scene (or kit highlights)
            let mut inspector_notes = Vec::new();
            let scene_notes: Vec<&StoryLineNote> = data
                .load_bearing_notes
                .iter()
                .filter(|n| scene_id.is_none() || n.scene_id == scene_id)
                .collect();
            for note in scene_notes {
                if first_chunk.is_none() {
                    first_chunk = Some(note.chunk_id.clone());
                }
                let is_withheld = note.note.trim().is_empty()
                    || note.note.to_ascii_lowercase().contains("withheld");
                let heading = if is_withheld {
                    if note.kind.eq_ignore_ascii_case("foreshadow") {
                        "FORESHADOW · WITHHELD".to_string()
                    } else {
                        format!("WITHHELD · {}", note.kind.to_ascii_uppercase())
                    }
                } else {
                    "LOAD-BEARING HERE".to_string()
                };
                let body = if is_withheld {
                    "The author withheld this note as a spoiler. Keep the wording close to the source; it pays off after this kit.".to_string()
                } else {
                    note.note.clone()
                };
                let glossary_hint = note
                    .fact_id
                    .as_deref()
                    .map(|f| format!("Linked fact: {f}"))
                    .unwrap_or_default();
                inspector_notes.push(StoryInspectorNote {
                    heading: heading.into(),
                    body: body.into(),
                    glossary_hint: glossary_hint.into(),
                    withheld: is_withheld,
                });
            }

            if inspector_notes.is_empty() && !data.withheld_labels.is_empty() {
                inspector_notes.push(StoryInspectorNote {
                    heading: "WITHHELD FROM THIS KIT".into(),
                    body: format!(
                        "{} entity or thread name{} withheld past the kit bound. Translate using the wording shown in this kit.",
                        data.withheld_labels.len(),
                        if data.withheld_labels.len() == 1 { " is" } else { "s are" }
                    )
                    .into(),
                    glossary_hint: "".into(),
                    withheld: true,
                });
            }

            (
                kicker,
                title,
                subtitle,
                inspector_threads,
                inspector_notes,
                scene_id,
                file_id,
                first_chunk,
            )
        };

        {
            let mut state = self.storylines.borrow_mut();
            state.active_scene_id = scene_id;
            state.active_file_id = file_id;
            state.active_chunk_id = chunk_id;
        }
        self.window.set_storylines_kicker(kicker.into());
        self.window.set_storylines_title(title.into());
        self.window.set_storylines_subtitle(subtitle.into());
        self.window
            .set_storylines_inspector_threads(ModelRc::new(VecModel::from(threads_out)));
        self.window
            .set_storylines_inspector_notes(ModelRc::new(VecModel::from(notes_out)));
        self.window.set_storylines_can_go(file_id.is_some());
        self.window.set_storylines_can_ask(true);
    }

    pub fn select_storylines_thread(&self, thread_id: &str) {
        let palette = self.theme().palette();
        let info = {
            let state = self.storylines.borrow();
            let Some(data) = state.data.as_ref() else { return };
            data.threads
                .iter()
                .enumerate()
                .find(|(_, t)| t.id == thread_id)
                .map(|(idx, t)| {
                    let title = if t.title.trim().is_empty() || t.title.contains("[unrevealed") {
                        format!("Thread {} · name withheld", idx + 1)
                    } else {
                        t.title.clone()
                    };
                    (
                        title,
                        t.status.clone(),
                        t.notes.clone(),
                        t.beats.len(),
                        thread_palette_color(palette, idx),
                    )
                })
        };
        if let Some((title, status, notes, beat_count, color)) = info {
            self.window.set_storylines_kicker(format!("Story thread · {status}").into());
            self.window.set_storylines_title(title.clone().into());
            self.window
                .set_storylines_subtitle(format!("{beat_count} beat(s) in this kit").into());
            self.window.set_storylines_inspector_threads(ModelRc::new(VecModel::from(vec![
                StoryInspectorThread {
                    title: title.into(),
                    summary: (if notes.is_empty() {
                        "Click any beat on this thread to inspect its scene and jump to its segments."
                    } else {
                        notes.as_str()
                    })
                    .into(),
                    meta: format!("Status: {status}").into(),
                    color,
                },
            ])));
            self.window
                .set_storylines_inspector_notes(ModelRc::new(VecModel::from(Vec::<StoryInspectorNote>::new())));
        }
    }

    /// "Go to segments" button in Story Lines: jump directly to the selected scene's file in Editor.
    pub fn storylines_go_to_segments(&self) {
        let file_id = self.storylines.borrow().active_file_id;
        let Some(file_id) = file_id else {
            drop(self.toasts.info("Select a scene on the map first."));
            return;
        };
        self.switch_view("editor");
        let index = self
            .workspace
            .borrow()
            .files
            .iter()
            .position(|f| f.id == file_id);
        if let Some(index) = index {
            self.open_file(index);
            self.window.invoke_focus_target();
        }
    }

    /// "Ask the author" button in Story Lines: open Kits view with the note field ready.
    pub fn storylines_ask_author(&self) {
        let chunk_id = self.storylines.borrow().active_chunk_id.clone();
        self.open_kits();
        if let Some(chunk_id) = chunk_id {
            let seg_idx = self
                .kits
                .borrow()
                .segments
                .iter()
                .position(|s| s.chunk_id == chunk_id);
            if let Some(idx) = seg_idx {
                self.choose_kit_segment(idx);
                self.choose_note_about(1); // Its chunk
            }
        }
        self.window.invoke_focus_kit_note();
    }
}
