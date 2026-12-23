//! English and French interface strings.

use crate::model::{EffectiveVerdict, Lang};

macro_rules! strings {
    ($($key:ident: $en:literal, $fr:literal;)+) => {
        /// Complete set of interface strings; both languages are checked at compile time.
        pub struct Strings {
            $(pub $key: &'static str,)+
        }

        static EN: Strings = Strings { $($key: $en,)+ };
        static FR: Strings = Strings { $($key: $fr,)+ };

        #[cfg(test)]
        const PAIRS: &[(&str, &str, &str)] = &[$((stringify!($key), $en, $fr),)+];
    };
}

strings! {
    // Views
    view_live: "Live", "Direct";
    view_distribution: "Distribution", "Distribution";
    view_spikes: "Spikes", "Pics";
    view_system: "System", "Système";

    // Status bar
    starting: "starting", "démarrage";
    capturing: "capturing", "capture";
    finished: "finished", "terminé";
    failed: "failed", "échec";
    lossless: "lossless", "sans perte";
    lossy: "events lost", "pertes";
    quiet: "quiet", "sobre";
    memory_short: "RAM", "RAM";

    // Verdict band
    no_measure: "no measurement yet", "aucune mesure pour l'instant";
    peak: "peak", "pic";

    // Banners
    frozen: "FROZEN at {t}", "FIGÉ à {t}";
    frozen_capturing: "capture continues", "la capture continue";
    frozen_finished: "capture finished", "capture terminée";
    frozen_failed: "capture stopped", "capture interrompue";
    resume: "Space resume", "Espace reprendre";
    done: "CAPTURE FINISHED", "CAPTURE TERMINÉE";
    done_hint: "n new capture", "n nouvelle capture";
    stopped: "CAPTURE STOPPED", "CAPTURE INTERROMPUE";
    incomplete: "Incomplete capture: {e} events and {b} buffers lost",
        "Capture incomplète : {e} événements et {b} tampons perdus";

    // Tables
    drivers: "Drivers", "Pilotes";
    driver: "Driver", "Pilote";
    all_drivers: "All drivers", "Tous les pilotes";
    sort: "sort", "tri";
    filter: "filter:", "filtre :";
    count: "Count", "Nombre";
    max: "Max", "Max";
    mean: "Mean", "Moyenne";
    per_second: "max per second", "max par seconde";
    unit_us: "µs", "µs";
    samples: "samples", "mesures";
    log_scale: "log scale", "échelle log";
    no_samples: "No {k} sample recorded for this selection.",
        "Aucune mesure {k} pour cette sélection.";
    switch_metric: "m switches between DPC and ISR.", "m bascule entre DPC et ISR.";
    of: "of", "sur";

    // Spikes
    time: "Time", "Heure";
    since: "Elapsed", "Depuis";
    kind: "Kind", "Type";
    duration_us: "Duration µs", "Durée µs";
    gap: "Gap", "Écart";
    newest_first: "newest first", "plus récents en haut";
    no_spikes: "No execution reached {t} µs since the capture started.",
        "Aucune exécution n'a atteint {t} µs depuis le début de la capture.";

    // System
    machine: "Machine", "Machine";
    capture: "Capture", "Capture";
    tool: "Tool", "Outil";
    processor: "Processor", "Processeur";
    cores_threads: "Cores / threads", "Cœurs / threads";
    windows: "Windows", "Windows";
    administrator: "Administrator", "Administrateur";
    power_plan: "Power plan", "Mode d'alimentation";
    timer: "Timer resolution", "Résolution du timer";
    vbs: "VBS", "VBS";
    hvci: "Memory integrity (HVCI)", "Intégrité mémoire (HVCI)";
    unavailable: "Unavailable", "Non disponible";
    enabled: "Enabled", "Active";
    disabled: "Disabled", "Inactive";
    yes: "Yes", "Oui";
    no: "No", "Non";
    integrity: "ETW integrity", "Intégrité ETW";
    integrity_ok: "Complete, nothing lost", "Complète, aucune perte";
    integrity_bad: "Incomplete, peaks are a minimum", "Incomplète, les pics sont un minimum";
    events_lost: "Events lost", "Événements perdus";
    buffers_lost: "Buffers lost", "Tampons perdus";
    buffers_written: "Buffers written", "Tampons écrits";
    buffers_free: "Free buffers", "Tampons libres";
    dpc_events: "DPC measured", "DPC mesurés";
    isr_events: "ISR measured", "ISR mesurées";
    thresholds: "Alert thresholds", "Seuils d'alerte";
    version: "Version", "Version";
    cpu_usage: "CPU (one core)", "CPU (un cœur)";
    private_memory: "Private memory", "Mémoire privée";
    refresh: "Refresh", "Rafraîchissement";
    refresh_quiet: "every 5 s (quiet mode)", "toutes les 5 s (mode sobre)";
    refresh_normal: "4 per second", "4 par seconde";
    read_only: "Read-only: latence-pilote changes no Windows, power or driver setting.",
        "Lecture seule : latence-pilote ne modifie aucun réglage Windows, d'alimentation ou de pilote.";

    // State screens
    waiting_title: "Waiting for the first measurements", "En attente des premières mesures";
    waiting_body: "The ETW kernel session is starting. Data usually appears within two seconds.",
        "La session noyau ETW démarre. Les données arrivent en général en moins de deux secondes.";
    open_body: "The ETW session is open. Data usually appears within two seconds.",
        "La session ETW est ouverte. Les données arrivent en général en moins de deux secondes.";
    empty_title: "The capture ended without any measurement", "La capture s'est terminée sans aucune mesure";
    denied_title: "Administrator rights required", "Droits administrateur requis";
    denied_body: "Windows only lets administrators read kernel DPC and ISR events. The tool stays read-only.",
        "Windows réserve la lecture des événements noyau DPC et ISR aux administrateurs. L'outil reste en lecture seule.";
    denied_action: "Enter  restart as administrator", "Entrée  relancer en administrateur";
    slots_title: "No ETW session available", "Aucune session ETW disponible";
    slots_body: "Windows limits the number of simultaneous kernel sessions and all are in use. Close other tracing or monitoring tools, then try again.",
        "Windows limite le nombre de sessions noyau simultanées et toutes sont occupées. Fermez les autres outils de trace ou de surveillance, puis réessayez.";
    health_title: "The capture produced no usable data", "La capture n'a produit aucune donnée exploitable";
    health_body: "The ETW session opened, but its events never arrived or could not be decoded. Another kernel tracing tool may be interfering.",
        "La session ETW s'est ouverte, mais ses événements ne sont pas arrivés ou n'ont pas pu être décodés. Un autre outil de trace noyau peut interférer.";
    busy_title: "Another capture is already running", "Une autre capture est déjà en cours";
    busy_body: "Only one latence-pilote session can run at a time. Close the other window, then try again.",
        "Une seule session latence-pilote peut fonctionner à la fois. Fermez l'autre fenêtre, puis réessayez.";
    platform_title: "Windows only", "Windows uniquement";
    platform_body: "DPC and ISR capture relies on ETW, which only exists on Windows.",
        "La capture DPC et ISR repose sur ETW, qui n'existe que sous Windows.";
    other_title: "The capture could not run", "La capture n'a pas pu fonctionner";
    other_body: "Windows refused or interrupted the ETW session.",
        "Windows a refusé ou interrompu la session ETW.";
    retry_action: "n  try again", "n  réessayer";
    detail: "Detail:", "Détail :";
    filter_empty_title: "No result for \"{f}\"", "Aucun résultat pour « {f} »";
    filter_empty_action: "Esc  clear the filter", "Échap  effacer le filtre";
    too_small: "Enlarge the window", "Agrandissez la fenêtre";
    too_small_min: "40×10 minimum", "40×10 minimum";

    // Confirmations and toasts
    reset_title: "Reset all measurements?", "Remettre les mesures à zéro ?";
    restart_title: "Start a new capture?", "Démarrer une nouvelle capture ?";
    discard_body: "{n} recorded events will be cleared.", "{n} événements enregistrés seront effacés.";
    confirm_action: "Enter  confirm", "Entrée  confirmer";
    cancel_action: "Esc  cancel", "Échap  annuler";
    toast_reset: "Measurements reset", "Mesures remises à zéro";
    toast_restarted: "New capture started", "Nouvelle capture démarrée";
    toast_done: "Done", "Terminé";
    toast_copied: "Markdown report copied to the clipboard", "Rapport Markdown copié dans le presse-papiers";
    toast_exported: "Exported to", "Exporté dans";
    toast_failed: "Failed:", "Échec :";
    toast_nothing: "Nothing measured yet", "Aucune mesure pour l'instant";
    toast_not_running: "Capture is over: press n to start a new one",
        "Capture terminée : appuyez sur n pour en démarrer une";
    toast_quiet_on: "Quiet mode: refresh every 5 s", "Mode sobre : rafraîchissement toutes les 5 s";
    toast_quiet_off: "Normal refresh", "Rafraîchissement normal";
    toast_elevating: "Requesting administrator rights", "Demande des droits administrateur";

    // Shortcut bar
    key_space: "Space", "Espace";
    key_enter: "Enter", "Entrée";
    key_esc: "Esc", "Échap";
    act_help: "help", "aide";
    act_quit: "quit", "quitter";
    act_freeze: "freeze", "figer";
    act_resume: "resume", "reprendre";
    act_sort: "sort", "trier";
    act_filter: "filter", "filtrer";
    act_scope: "all/driver", "tous/pilote";
    act_export: "export", "exporter";
    act_copy: "copy", "copier";
    act_reset: "reset", "zéro";
    act_new: "new capture", "nouvelle capture";
    act_details: "distribution", "distribution";
    act_scroll: "scroll", "défiler";
    act_select: "select", "choisir";
    act_apply: "apply", "valider";
    act_clear: "clear", "effacer";
    act_clear_filter: "clear filter", "effacer le filtre";

    // Help
    help_title: "Keyboard", "Clavier";
    help_views: "switch view (AZERTY & é \" ' also work)", "changer de vue (aussi & é \" ')";
    help_tab: "next / previous view", "vue suivante / précédente";
    help_move: "select a row, scroll", "choisir une ligne, défiler";
    help_page: "page, first, last", "page, début, fin";
    help_sort: "sort column, s reverses the order", "colonne de tri, s inverse l'ordre";
    help_enter: "open the distribution of the selected driver", "ouvrir la distribution du pilote choisi";
    help_freeze: "freeze the display, the capture continues", "figer l'affichage, la capture continue";
    help_filter: "filter by name, label or category", "filtrer par nom, libellé ou catégorie";
    help_metric: "switch between DPC and ISR", "basculer entre DPC et ISR";
    help_scope: "distribution: driver or all drivers", "distribution : pilote ou tous les pilotes";
    help_reset: "reset (asks first)", "remettre à zéro (avec confirmation)";
    help_new: "new capture", "nouvelle capture";
    help_export: "export JSON and Markdown / copy Markdown", "exporter JSON et Markdown / copier le Markdown";
    help_lang: "English / French", "anglais / français";
    help_quiet: "quiet mode, refresh every 5 s", "mode sobre, rafraîchi toutes les 5 s";
    help_quit: "quit", "quitter";
    help_reading: "Reading the profile", "Lire le profil";
    help_core: "p50 to p99: almost all executions", "p50 à p99 : presque toutes les exécutions";
    help_tail: "p99 to the maximum: rare slow executions", "p99 au maximum : exécutions lentes et rares";
    help_mark: "maximum", "maximum";
    help_limit: "{t} µs watch threshold", "seuil d'attention de {t} µs";
    help_missing: "not enough samples for this percentile", "pas assez de mesures pour ce centile";
}

pub fn strings(lang: Lang) -> &'static Strings {
    match lang {
        Lang::En => &EN,
        Lang::Fr => &FR,
    }
}

/// Replaces `{key}` in a localized template.
pub fn fill(template: &str, key: char, value: &str) -> String {
    template.replace(&format!("{{{key}}}"), value)
}

pub const fn verdict_tag(verdict: EffectiveVerdict, lang: Lang) -> &'static str {
    match (verdict, lang) {
        (EffectiveVerdict::Pending, Lang::En) => "[ PENDING ]",
        (EffectiveVerdict::Pending, Lang::Fr) => "[ EN ATTENTE ]",
        (EffectiveVerdict::Ok, _) => "[ OK ]",
        (EffectiveVerdict::Partial, Lang::En) => "[ PARTIAL ]",
        (EffectiveVerdict::Partial, Lang::Fr) => "[ PARTIEL ]",
        (EffectiveVerdict::Watch, Lang::En) => "[ WATCH ]",
        (EffectiveVerdict::Watch, Lang::Fr) => "[ ATTENTION ]",
        (EffectiveVerdict::Critical, Lang::En) => "[ CRITICAL ]",
        (EffectiveVerdict::Critical, Lang::Fr) => "[ CRITIQUE ]",
    }
}

/// Localized driver category; unknown identifiers are shown as-is.
pub fn category(id: &str, lang: Lang) -> &str {
    match (id, lang) {
        ("gpu", _) => "GPU",
        ("network", Lang::En) => "Network",
        ("network", Lang::Fr) => "Réseau",
        ("audio", _) => "Audio",
        ("usb", Lang::En) => "USB and input",
        ("usb", Lang::Fr) => "USB et entrées",
        ("storage", Lang::En) => "Storage",
        ("storage", Lang::Fr) => "Stockage",
        ("system", Lang::En) => "System",
        ("system", Lang::Fr) => "Système",
        ("anticheat", Lang::En) => "Anti-cheat",
        ("anticheat", Lang::Fr) => "Anti-triche",
        ("monitoring", Lang::En) => "Monitoring",
        ("monitoring", Lang::Fr) => "Surveillance",
        _ => id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(text: &str) -> Vec<&str> {
        let mut found: Vec<_> = text
            .match_indices('{')
            .filter_map(|(i, _)| text.get(i..i + 3))
            .collect();
        found.sort_unstable();
        found
    }

    #[test]
    fn strings_are_filled_in_and_share_placeholders() {
        for (key, en, fr) in PAIRS {
            assert!(!en.trim().is_empty(), "{key} (en)");
            assert!(!fr.trim().is_empty(), "{key} (fr)");
            assert_eq!(placeholders(en), placeholders(fr), "{key}");
        }
    }

    #[test]
    fn english_strings_are_not_french() {
        for (key, en, _) in PAIRS {
            let accented = en.chars().any(|c| "éèêàçùœÉÀ".contains(c));
            assert!(!accented || *key == "help_views", "{key}: {en}");
        }
    }

    #[test]
    fn verdict_tags_match_both_languages() {
        let tags = |lang| {
            [
                EffectiveVerdict::Ok,
                EffectiveVerdict::Watch,
                EffectiveVerdict::Critical,
                EffectiveVerdict::Partial,
                EffectiveVerdict::Pending,
            ]
            .map(|v| verdict_tag(v, lang))
        };
        assert_eq!(
            tags(Lang::Fr),
            [
                "[ OK ]",
                "[ ATTENTION ]",
                "[ CRITIQUE ]",
                "[ PARTIEL ]",
                "[ EN ATTENTE ]"
            ]
        );
        assert_eq!(
            tags(Lang::En),
            [
                "[ OK ]",
                "[ WATCH ]",
                "[ CRITICAL ]",
                "[ PARTIAL ]",
                "[ PENDING ]"
            ]
        );
    }

    #[test]
    fn templates_and_categories() {
        assert_eq!(fill("a {t} b", 't', "1"), "a 1 b");
        assert_eq!(category("network", Lang::Fr), "Réseau");
        assert_eq!(category("other", Lang::Fr), "other");
    }
}
