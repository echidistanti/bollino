//! The texts of the window, in Italian and English.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    It,
    En,
}

impl Lang {
    /// The language of the system: Italian where it speaks Italian, English everywhere else.
    pub fn system() -> Lang {
        // Windows and macOS do not tell a program its language through the environment.
        #[cfg(not(target_os = "linux"))]
        let said = sys_locale::get_locale().unwrap_or_default();
        #[cfg(target_os = "linux")]
        let said = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(|v| std::env::var(v).ok())
            .find(|v| !v.is_empty())
            .unwrap_or_default();
        if said.to_lowercase().starts_with("it") {
            Lang::It
        } else {
            Lang::En
        }
    }
}

/// "1 file", "12 files".
pub fn files(l: Lang, n: usize) -> String {
    match (l, n) {
        (Lang::En, n) if n != 1 => format!("{n} files"),
        _ => format!("{n} file"),
    }
}

/// The text with this key. An unknown key gives itself back, and a test makes sure there is none.
pub fn tr(l: Lang, key: &'static str) -> &'static str {
    match TEXTS.iter().find(|(k, _, _)| *k == key) {
        Some((_, it, en)) => match l {
            Lang::It => it,
            Lang::En => en,
        },
        None => key,
    }
}

const TEXTS: &[(&str, &str, &str)] = &[
    // Fields
    ("title", "Titolo", "Title"),
    ("artist", "Artista", "Artist"),
    ("album", "Album", "Album"),
    ("albumartist", "Artista dell'album", "Album artist"),
    ("year", "Anno", "Year"),
    ("track", "Traccia", "Track"),
    ("discnumber", "Disco", "Disc"),
    ("genre", "Genere", "Genre"),
    ("composer", "Compositore", "Composer"),
    ("comment", "Commento", "Comment"),
    ("_file", "Nome del file", "File name"),
    ("_folder", "Cartella", "Folder"),
    ("_kind", "Tipo", "Type"),
    ("_length", "Durata", "Length"),
    ("_bitrate", "Bitrate", "Bitrate"),
    ("_size", "Dimensione", "Size"),
    // Menus
    ("menu_file", "File", "File"),
    ("menu_edit", "Modifica", "Edit"),
    ("menu_view", "Vista", "View"),
    ("menu_tag", "Tag", "Tag"),
    ("menu_convert", "Converti", "Convert"),
    ("menu_help", "Aiuto", "Help"),
    ("open_folder", "Apri cartella…", "Open Folder…"),
    ("open_files", "Apri file…", "Open Files…"),
    ("save", "Salva", "Save"),
    ("reload", "Rileggi i file", "Reload Files"),
    ("play", "Riproduci", "Play"),
    ("reveal", "Mostra nella cartella", "Show in Folder"),
    ("remove_from_list", "Togli dall'elenco", "Remove from List"),
    ("clear_list", "Svuota l'elenco", "Clear List"),
    ("settings", "Impostazioni…", "Settings…"),
    ("quit", "Esci", "Quit"),
    ("hide_app", "Nascondi Bollino", "Hide Bollino"),
    ("hide_others", "Nascondi altre", "Hide Others"),
    ("show_all", "Mostra tutte", "Show All"),
    ("undo", "Annulla", "Undo"),
    ("redo", "Ripeti", "Redo"),
    ("undo_of_tags", "tag di", "tags of"),
    ("undo_of_names", "nomi di", "names of"),
    ("undo_tags", "Annulla modifica dei tag", "Undo Tag Change"),
    ("undo_names", "Annulla cambio dei nomi", "Undo Rename"),
    ("redo_tags", "Ripeti modifica dei tag", "Redo Tag Change"),
    ("redo_names", "Ripeti cambio dei nomi", "Redo Rename"),
    ("select_all", "Seleziona tutto", "Select All"),
    ("find", "Filtra", "Filter"),
    ("cut", "Taglia", "Cut"),
    ("copy", "Copia", "Copy"),
    ("paste", "Incolla", "Paste"),
    ("show_panel", "Mostra pannello dei tag", "Show Tag Panel"),
    ("hide_panel", "Nascondi pannello dei tag", "Hide Tag Panel"),
    ("show_toolbar", "Mostra barra degli strumenti", "Show Toolbar"),
    ("hide_toolbar", "Nascondi barra degli strumenti", "Hide Toolbar"),
    ("full_screen", "Passa a schermo intero", "Enter Full Screen"),
    ("full_screen_exit", "Esci da schermo intero", "Exit Full Screen"),
    ("columns", "Colonne", "Columns"),
    ("zoom_in", "Ingrandisci il testo", "Zoom In"),
    ("zoom_out", "Riduci il testo", "Zoom Out"),
    ("zoom_reset", "Dimensione normale", "Actual Size"),
    ("extended", "Campi estesi…", "Extended Tags…"),
    ("cover_set", "Sostituisci copertina…", "Replace Cover…"),
    ("cover_remove", "Rimuovi copertina", "Remove Cover"),
    ("clear_tags", "Svuota i tag", "Clear Tags"),
    ("online", "Cerca online…", "Search Online…"),
    ("rename", "Nome dal tag…", "Name from Tags…"),
    ("from_name", "Tag dal nome…", "Tags from Name…"),
    ("replace", "Sostituisci…", "Replace…"),
    ("case", "Maiuscole…", "Change Case…"),
    ("number", "Numera le tracce…", "Number Tracks…"),
    ("shortcuts", "Scorciatoie da tastiera", "Keyboard Shortcuts"),
    ("website", "Bollino su GitHub", "Bollino on GitHub"),
    ("about", "Informazioni su Bollino", "About Bollino"),
    // Toolbar
    ("tool_open", "Apri", "Open"),
    ("tool_rename", "Nome dal tag", "Name from tags"),
    ("tool_from_name", "Tag dal nome", "Tags from name"),
    ("tool_replace", "Sostituisci", "Replace"),
    ("tool_case", "Maiuscole", "Case"),
    ("tool_number", "Numera", "Number"),
    ("tool_online", "Cerca online", "Search online"),
    ("tool_more", "Altro", "More"),
    // Window
    ("minimize", "Riduci a icona", "Minimize"),
    ("maximize", "Ingrandisci", "Maximize"),
    ("restore", "Ripristina", "Restore"),
    ("close", "Chiudi", "Close"),
    ("toolbar_name", "Strumenti", "Tools"),
    ("list_name", "Elenco dei file", "File list"),
    ("sort_by", "Ordina per", "Sort by"),
    ("empty_title", "Apri una cartella di musica", "Open a folder of music"),
    (
        "empty_body",
        "Oppure trascina qui file e cartelle, o incollali con Ctrl+V.",
        "Or drop files and folders here, or paste them with Ctrl+V.",
    ),
    (
        "no_match",
        "Nessun file corrisponde al filtro",
        "No file matches the filter",
    ),
    ("drop", "Aggiungi all'elenco", "Add to the list"),
    // Panel
    ("panel_none", "Nessun file selezionato", "No file selected"),
    ("selected", "selezionati", "selected"),
    ("selected_one", "selezionato", "selected"),
    ("mixed", "Valori diversi", "Different values"),
    ("mixed_short", "Vari", "Mixed"),
    ("will_clear", "Sarà svuotato", "Will be cleared"),
    (
        "clear_field",
        "Svuota in tutti i file selezionati",
        "Clear in all the selected files",
    ),
    ("cover", "Copertina", "Cover"),
    ("cover_none", "Nessuna copertina", "No cover"),
    ("cover_hint", "Trascina qui un'immagine", "Drop a picture here"),
    ("cover_unseen", "Anteprima non disponibile", "No preview available"),
    ("covers_differ", "Copertine diverse", "Different covers"),
    ("cover_use", "Usa come copertina", "Use as cover"),
    (
        "cover_elsewhere",
        "Per cambiare la copertina, seleziona i file e lascia l'immagine nel riquadro della copertina",
        "To change the cover, select the files and drop the picture on the cover",
    ),
    (
        "cover_pick",
        "Seleziona prima i file a cui dare la copertina",
        "Select the files that get the cover first",
    ),
    (
        "cover_kind",
        "La copertina dev'essere JPEG o PNG",
        "A cover has to be a JPEG or a PNG",
    ),
    ("cover_replace", "Sostituisci…", "Replace…"),
    ("cover_add", "Aggiungi…", "Add…"),
    ("cover_delete", "Rimuovi", "Remove"),
    // Status
    ("reading", "Lettura dei file", "Reading files"),
    ("writing", "Scrittura", "Writing"),
    ("saved", "Tag salvati in", "Tags saved in"),
    ("renamed", "Nome cambiato a", "Renamed"),
    ("undone", "Annullato in", "Undone in"),
    ("redone", "Ripetuto in", "Redone in"),
    ("nothing_changed", "Nessuna modifica da scrivere", "Nothing to write"),
    ("failed", "non riusciti", "failed"),
    ("details", "Dettagli", "Details"),
    ("of", "di", "of"),
    ("read_only", "Sola lettura", "Read-only"),
    ("unreadable", "Non leggibile", "Unreadable"),
    ("no_audio", "Nessun file audio trovato", "No audio files found"),
    // Dialogs
    ("cancel", "Annulla", "Cancel"),
    ("done", "Fine", "Done"),
    ("apply", "Applica", "Apply"),
    ("rename_title", "Rinomina i file dai tag", "Rename files from tags"),
    (
        "from_name_title",
        "Ricava i tag dal nome del file",
        "Get tags from file names",
    ),
    (
        "replace_title",
        "Trova e sostituisci nei tag",
        "Find and replace in tags",
    ),
    ("case_title", "Maiuscole e minuscole", "Change case"),
    ("number_title", "Numera le tracce", "Number tracks"),
    ("mask", "Maschera", "Mask"),
    ("recent", "Recenti", "Recent"),
    (
        "rename_help",
        "Una / crea cartelle. [ ] nasconde un pezzo se il campo è vuoto. $num(%track%,2) scrive 03.",
        "A / makes folders. [ ] hides a piece when its field is empty. $num(%track%,2) writes 03.",
    ),
    (
        "from_name_help",
        "Una / legge anche il nome della cartella. %dummy% salta un pezzo.",
        "A / reads the folder name as well. %dummy% skips a piece.",
    ),
    ("before", "Prima", "Before"),
    ("after", "Dopo", "After"),
    ("st_unchanged", "Uguale", "Unchanged"),
    ("st_exists", "Esiste già", "Already exists"),
    ("st_duplicate", "Nome doppio", "Duplicate"),
    ("st_no_match", "Non corrisponde", "No match"),
    ("st_no_name", "Campo vuoto", "Empty field"),
    ("do_rename", "Rinomina", "Rename"),
    ("do_write", "Scrivi in", "Write to"),
    ("find_text", "Trova", "Find"),
    ("replace_with", "Sostituisci con", "Replace with"),
    ("in_field", "Nel campo", "In field"),
    ("all_fields", "Tutti i campi", "All fields"),
    ("match_case", "Distingui maiuscole", "Match case"),
    ("use_regex", "Espressione regolare", "Regular expression"),
    ("case_title_case", "Ogni Parola", "Every Word"),
    ("case_sentence", "Solo la prima", "First only"),
    ("case_upper", "TUTTE", "ALL CAPS"),
    ("case_lower", "nessuna", "lower case"),
    ("start_at", "Parti da", "Start at"),
    (
        "with_total",
        "Scrivi anche il totale (3/12)",
        "Write the total too (3/12)",
    ),
    (
        "per_folder",
        "Ricomincia in ogni cartella",
        "Start again in every folder",
    ),
    ("with_zero", "Zero davanti (03)", "Leading zero (03)"),
    (
        "number_help",
        "Segue l'ordine dell'elenco: per cambiarlo, clicca sul titolo di una colonna.",
        "Follows the order of the list: click a column title to change it.",
    ),
    // Masks
    ("mask_unknown_field", "Campo sconosciuto", "Unknown field"),
    ("mask_unclosed", "Manca la chiusura di", "Not closed"),
    ("mask_unknown_function", "Funzione sconosciuta", "Unknown function"),
    ("mask_not_a_number", "Qui serve un numero", "A number goes here"),
    ("mask_empty", "Scrivi una maschera", "Write a mask"),
    ("mask_twice", "Campo ripetuto", "Repeated field"),
    (
        "mask_not_for_reading",
        "Funzioni e parti facoltative valgono solo per rinominare",
        "Functions and optional parts only work for renaming",
    ),
    ("mask_no_field", "Serve almeno un campo", "At least one field is needed"),
    // Extended tags
    ("extended_title", "Campi estesi", "Extended tags"),
    ("add_field", "Aggiungi campo", "Add field"),
    ("no_fields", "Questi file non hanno campi", "These files have no fields"),
    ("k_track_total", "Tracce in tutto", "Total tracks"),
    ("k_disc_total", "Dischi in tutto", "Total discs"),
    ("k_label", "Etichetta", "Label"),
    ("k_publisher", "Editore", "Publisher"),
    ("k_conductor", "Direttore", "Conductor"),
    ("k_lyricist", "Paroliere", "Lyricist"),
    ("k_lyrics", "Testo", "Lyrics"),
    ("k_copyright", "Copyright", "Copyright"),
    ("k_encoder_settings", "Impostazioni di codifica", "Encoder settings"),
    ("k_encoder_software", "Programma di codifica", "Encoder software"),
    ("k_encoded_by", "Codificato da", "Encoded by"),
    // Online
    ("online_title", "Cerca l'album su {}", "Find the album on {}"),
    ("search", "Cerca", "Search"),
    ("searching", "Ricerca…", "Searching…"),
    ("no_results", "Nessun album trovato", "No album found"),
    (
        "online_hint",
        "Scrivi artista e album, poi Cerca.",
        "Type artist and album, then Search.",
    ),
    (
        "pick_release",
        "Scegli un'edizione a sinistra.",
        "Pick a release on the left.",
    ),
    ("tracks", "tracce", "tracks"),
    ("no_track", "Nessuna traccia", "No track"),
    ("cover_missing", "Copertina non disponibile", "No cover available"),
    ("net_offline", "Nessuna connessione a {}", "Cannot reach {}"),
    (
        "net_busy",
        "{} è ancora occupato: riprova tra poco, o cambia servizio nelle impostazioni",
        "{} is still busy: try again shortly, or change service in the settings",
    ),
    (
        "net_waiting",
        "{} è occupato: riprovo per 30 secondi",
        "{} is busy: trying again for 30 seconds",
    ),
    ("net_not_found", "Non trovato", "Not found"),
    ("net_other", "Errore di rete", "Network error"),
    // Settings
    ("settings_title", "Impostazioni", "Settings"),
    ("language", "Lingua", "Language"),
    ("source", "Cerca gli album su", "Look for albums on"),
    (
        "source_help",
        "Deezer risponde subito e conosce gli album in streaming. MusicBrainz conosce edizioni e ristampe, ma è spesso occupato.",
        "Deezer answers at once and knows the albums it streams. MusicBrainz knows editions and reissues, but is often busy.",
    ),
    ("lang_system", "Sistema", "System"),
    ("mode", "Aspetto", "Appearance"),
    ("mode_light", "Chiaro", "Light"),
    ("mode_dark", "Scuro", "Dark"),
    ("accent", "Colore", "Colour"),
    (
        "accents",
        "Ottanio Blu Viola Magenta Rosso Verde Grafite",
        "Teal Blue Violet Magenta Red Green Graphite",
    ),
    (
        "id3v23",
        "Scrivi sempre ID3v2.3 negli MP3",
        "Always write ID3v2.3 in MP3 files",
    ),
    (
        "id3v23_help",
        "Per autoradio e lettori datati. Altrimenti ogni file tiene la versione che ha.",
        "For old car stereos and players. Otherwise each file keeps its version.",
    ),
    ("about_body", "Editor di tag audio", "Audio tag editor"),
    ("errors_title", "Cosa non è riuscito", "What went wrong"),
    // Errors
    ("err_missing", "Il file non c'è più", "The file is gone"),
    (
        "err_away",
        "La cartella non si trova: se è su un altro disco, ricollegalo e riprova",
        "Its folder is not there: if it is on another disk, connect it and try again",
    ),
    (
        "err_history",
        "queste modifiche non si potranno annullare dopo la chiusura",
        "these changes cannot be undone after closing",
    ),
    (
        "history_lost",
        "Lo storico per annullare era illeggibile: l'ho messo da parte e riparto da zero",
        "The undo history could not be read: it was put aside and a new one starts",
    ),
    (
        "writer_gone",
        "La scrittura si è fermata: chiudi e riapri Bollino",
        "Writing has stopped: close Bollino and open it again",
    ),
    (
        "err_read_only",
        "Il file o la cartella sono in sola lettura",
        "The file or its folder is read-only",
    ),
    ("err_unreadable", "File non leggibile", "Unreadable file"),
    (
        "err_no_place",
        "Questo formato non prevede il campo",
        "This format has no such field",
    ),
    ("err_bad_year", "Anno non valido", "Not a year"),
    (
        "err_bad_picture",
        "Immagine non valida per questo file",
        "Not a picture this file can hold",
    ),
    (
        "err_exists",
        "Esiste già un file con questo nome",
        "A file with that name already exists",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::path::Path;

    fn sources(dir: &Path, out: &mut String) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            if e.path().is_dir() {
                sources(&e.path(), out);
            } else {
                out.push_str(&std::fs::read_to_string(e.path()).unwrap());
            }
        }
    }

    #[test]
    fn every_key_has_its_text() {
        let keys: HashSet<&str> = TEXTS.iter().map(|(k, _, _)| *k).collect();
        assert_eq!(keys.len(), TEXTS.len(), "a key is there twice");
        assert!(TEXTS.iter().all(|(_, it, en)| !it.is_empty() && !en.is_empty()));
        let mut code = String::new();
        sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut code);
        let asked = regex::Regex::new(r#"\btr\(\s*[\w.()]+,\s*"(\w+)"\s*,?\s*\)"#).unwrap();
        for c in asked.captures_iter(&code) {
            assert!(keys.contains(&c[1]), "no text for {}", &c[1]);
        }
    }
}
